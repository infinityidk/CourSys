use super::{Desktop, Mode, batch, cache::Recent};
use crate::{
    api::error::AppError,
    models::catalog::CatalogResponse,
    nces::{ACCOUNT_STATE, SITE},
    reviews::Event,
};
use reqwest::Url;
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, OnceCell, Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const RATE_LIMIT: &str = "NCES 请求过于频繁，请稍后查看";
const PARALLEL: usize = 3;
const MAX_RESPONSE: usize = 4 * 1024 * 1024;
const LOGIN: &str = "未能登录 NCES，请在 CourSys 中重试";
const VERIFY: &str = "请在 CourSys 中完成 NCES 验证后重试";
const UNAVAILABLE: &str = "NCES 暂时无法读取，请稍后再试";

#[derive(Clone, PartialEq, Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Query {
    /// 准确的 TIS 课程号，如 CS203。
    code: String,
    /// 先省略以查询各教师的课程记录，再传入对应的 NCES id 获取点评。不同于 TIS 课程 ID。
    nces_course_id: Option<u64>,
    /// 页码从 1 开始。按需翻页，点评按发布时间从新到旧。
    #[serde(default = "first_page")]
    page: u32,
    /// 可按批量结果中的 review_id 单独取本页的一条长评。
    review_id: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    /// 1 到 24 个课号或教师记录页。返回顺序与输入一致。
    queries: Vec<Query>,
    /// 在完整可见正文中按字面检索，忽略大小写。最多 16 个词，返回各词次数和首处上下文。
    #[serde(default)]
    keywords: Vec<String>,
    /// 默认返回本页所有可见正文。广泛筛选时设为 true，仅返回统计、点评 ID 和关键词证据。
    #[serde(default)]
    summary_only: bool,
}

fn first_page() -> u32 {
    1
}

fn format_page(page: &Value, words: &batch::Keywords, summary_only: bool) -> Value {
    let Some(reviews) = page["reviews"].as_array() else {
        return page.clone();
    };
    let mut stats = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    let mut hits = Vec::new();
    let mut ids = Vec::new();
    for review in reviews {
        ids.push(&review["review_id"]);
        for field in ["term", "difficulty", "homework", "grading", "gain"] {
            if let Some(value) = review[field].as_str().filter(|s| !s.is_empty()) {
                *stats.entry(field).or_default().entry(value).or_default() += 1;
            }
        }
        let matches = words.matches(review["text"].as_str().unwrap_or_default());
        if !matches.is_empty() {
            hits.push(
                json!({"review_id":review["review_id"],"term":review["term"],
                "source":review["source"],"matches":matches}),
            );
        }
    }
    if !summary_only {
        let mut result = page.clone();
        result["hits"] = json!(hits);
        result["stats"] = json!(stats);
        return result;
    }
    json!({"code":page["code"],"nces_course_id":page["nces_course_id"],
        "teachers":page["reviews"][0]["teachers"], "page":page["page"],
        "review_ids":ids,"visible":reviews.len(),"omitted":page["omitted"],
        "stats":stats,"hits":hits,"source":page["source"],"next_page":page["next_page"]})
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Directory {
    pub semester: String,
    /// 首次省略，之后使用 next_offset。偏移量按 NCES 原列表计算。
    offset: Option<u32>,
    /// 每批扫描 1 至 100 条 NCES 教师记录，默认 100。
    limit: Option<u32>,
    /// 只保留至少这么多条评价的记录，默认 1。
    min_reviews: Option<usize>,
}

fn directory_url(page: u32, mode: Mode) -> Url {
    let mut url = Url::parse(SITE).unwrap();
    url.set_path(if mode == Mode::Guest {
        "/api/v1/course"
    } else {
        "/courses"
    });
    url.query_pairs_mut()
        .append_pair("sort_by", "review_count")
        .append_pair("page", &page.to_string());
    if mode == Mode::Guest {
        url.query_pairs_mut().append_pair("per_page", "100");
    }
    url
}

fn score<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_f64()
        .or_else(|| v.as_str()?.parse::<f64>().ok())
        .filter(|n| n.is_finite()))
}

#[derive(Deserialize)]
struct Course {
    course_code: String,
    teacher_names: Option<String>,
}

#[derive(Deserialize)]
struct Hit {
    id: u64,
    name: String,
    #[serde(flatten)]
    course: Course,
    #[serde(default, deserialize_with = "score")]
    rate_average: Option<f64>,
    review_count: usize,
    #[serde(default, deserialize_with = "score")]
    grading_score: Option<f64>,
    #[serde(default, deserialize_with = "score")]
    homework_score: Option<f64>,
    #[serde(default, deserialize_with = "score")]
    difficulty_score: Option<f64>,
    #[serde(default, deserialize_with = "score")]
    gain_score: Option<f64>,
}

impl Hit {
    fn summary(&self) -> Value {
        json!({"nces_course_id":self.id,"name":self.name,"teachers":self.course.teacher_names,
            "rating":self.rate_average,"review_count":self.review_count,"grading_score":self.grading_score,
            "homework_score":self.homework_score,"difficulty_score":self.difficulty_score,"gain_score":self.gain_score,
            "source":format!("{SITE}/course/{}",self.id)})
    }
}

#[derive(Deserialize)]
struct Review {
    id: u64,
    course: Course,
    term_display: Option<String>,
    rate: Option<f64>,
    difficulty_display: Option<String>,
    homework_display: Option<String>,
    grading_display: Option<String>,
    gain_display: Option<String>,
    content: Option<String>,
    only_visible_to_student: bool,
    is_hidden: bool,
    is_blocked: bool,
}

#[derive(Deserialize)]
struct Page<T> {
    items: Vec<T>,
    pages: Option<u32>,
    more: Option<bool>,
}

impl<T> Page<T> {
    fn has_more(&self, page: u32) -> bool {
        self.pages.map(|n| page < n).or(self.more).unwrap_or(false)
    }
}

fn bad() -> AppError {
    AppError::bad_request(UNAVAILABLE)
}

impl Query {
    fn url(&self, api: bool) -> Url {
        let mut url = Url::parse(SITE).unwrap();
        let prefix = if api { "/api/v1" } else { "" };
        if let Some(id) = self.nces_course_id {
            let suffix = if api { "/reviews" } else { "" };
            url.set_path(&format!("{prefix}/course/{id}{suffix}"));
            url.query_pairs_mut().append_pair("sort_by", "pubtime_desc");
        } else {
            url.set_path(if api { "/api/v1/search" } else { "/search/" });
            url.query_pairs_mut()
                .append_pair("q", self.code.trim())
                .append_pair("type", "course");
        }
        let page = self.page;
        url.query_pairs_mut().append_pair("page", &page.to_string());
        if api {
            url.query_pairs_mut().append_pair(
                "per_page",
                if self.nces_course_id.is_some() {
                    "20"
                } else {
                    "10"
                },
            );
        }
        url
    }

    fn result(&self, data: Value, mode: Mode) -> Result<Value, AppError> {
        let page = self.page;
        let code = self.code.trim();
        let source = self.url(false);
        if let Some(id) = self.nces_course_id {
            if data["course_code"]
                .as_str()
                .is_some_and(|actual| !actual.eq_ignore_ascii_case(code))
            {
                return Err(AppError::bad_request(
                    "课号与 NCES 课程记录不匹配，请核对 nces_course_id",
                ));
            }
            let reviews: Page<Review> = serde_json::from_value(data).map_err(|_| bad())?;
            let more = reviews.has_more(page);
            let count = reviews.items.len();
            if count > 0
                && reviews
                    .items
                    .iter()
                    .all(|r| !r.course.course_code.eq_ignore_ascii_case(code))
            {
                return Err(AppError::bad_request(
                    "课号与 NCES 课程记录不匹配，请核对 nces_course_id",
                ));
            }
            let items: Vec<_> = reviews.items.into_iter()
                .filter(|r| !r.is_hidden && !r.is_blocked && (mode == Mode::Campus || !r.only_visible_to_student))
                .filter(|r| r.course.course_code.eq_ignore_ascii_case(code))
                .filter_map(|r| {
                    let raw = r.content?;
                    let text = if mode == Mode::Guest {
                        let doc = dom_query::Document::fragment(raw);
                        doc.select("script,style,iframe,object,noscript").remove();
                        doc.formatted_text().to_string()
                    } else { raw };
                    let text = text.trim();
                    if text.is_empty() { return None; }
                    Some(json!({"review_id":r.id,"term":r.term_display,"teachers":r.course.teacher_names,"rating":r.rate,
                        "difficulty":r.difficulty_display,"homework":r.homework_display,"grading":r.grading_display,
                        "gain":r.gain_display,"text":text,
                        "source":format!("{SITE}/course/{id}#review-{}",r.id)}))
                }).collect();
            Ok(
                json!({"code":code, "nces_course_id":id,"reviews":items, "page":page, "omitted":count-items.len(),
                "next_page":more.then_some(page+1), "source":source.as_str()}),
            )
        } else {
            let hits: Page<Hit> = serde_json::from_value(data).map_err(|_| bad())?;
            let more = hits.has_more(page);
            let courses: Vec<_> = hits
                .items
                .into_iter()
                .filter(|h| h.course.course_code.eq_ignore_ascii_case(code))
                .map(|h| h.summary())
                .collect();
            Ok(
                json!({"code":code,"page":page,"courses":courses,"source":source.as_str(),"next_page":more.then_some(page+1)}),
            )
        }
    }
}

// The guest client has no cookie store, no redirect policy to another site and
// never receives the authenticated TIS or NCES client.
fn public_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("CourSys/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| bad())
}

fn retry_after(header: Option<&str>) -> u64 {
    let Some(value) = header else { return 60 };
    if let Ok(seconds) = value.trim().parse::<u32>() {
        return u64::from(seconds.max(1));
    }
    chrono::DateTime::parse_from_rfc2822(value)
        .map(|end| (end.timestamp() - chrono::Utc::now().timestamp()).max(1) as u64)
        .unwrap_or(60)
}

async fn public(client: &reqwest::Client, url: Url) -> Result<Value, AppError> {
    let mut response = client.get(url).send().await.map_err(|_| bad())?;
    match response.status().as_u16() {
        429 => {
            let wait = retry_after(
                response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|s| s.to_str().ok()),
            );
            return Err(AppError::rate_limited(RATE_LIMIT, wait));
        }
        401 | 403 | 300..=399 => return Err(AppError::bad_request(VERIFY)),
        200 => {}
        _ => return Err(bad()),
    }
    if !response
        .headers()
        .get("content-type")
        .is_some_and(|v| v.as_bytes().starts_with(b"application/json"))
    {
        return Err(AppError::bad_request(VERIFY));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| bad())? {
        if body.len() + chunk.len() > MAX_RESPONSE {
            return Err(bad());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| bad())
}

pub(crate) struct Inspection {
    url: Url,
    key: Uuid,
    stop: CancellationToken,
    reply: mpsc::Sender<Result<Option<Value>, &'static str>>,
}

impl Inspection {
    pub fn run(self, member: Option<&wry::WebView>) {
        let Self {
            url,
            key,
            stop,
            reply,
        } = self;
        if stop.is_cancelled() || reply.is_closed() {
            return;
        }
        let Some(view) = member else {
            let _ = reply.try_send(Err(LOGIN));
            return;
        };
        if !view
            .url()
            .ok()
            .and_then(|s| Url::parse(&s).ok())
            .is_some_and(|u| u.origin() == url.origin())
        {
            let _ = reply.try_send(Err(LOGIN));
            return;
        }
        let js = format!(
            "{}({}, 'coursys-{key}', {ACCOUNT_STATE})",
            include_str!("review_reader.js"),
            json!(url.as_str())
        );
        let _ = view.evaluate_script_with_callback(&js, move |raw| {
            let value = if raw.len() > MAX_RESPONSE {
                Err(UNAVAILABLE)
            } else {
                serde_json::from_str(&raw).map_err(|_| UNAVAILABLE)
            };
            let _ = reply.try_send(value);
        });
    }
}

async fn read_page(
    desktop: &Desktop,
    url: &Url,
    stop: &CancellationToken,
) -> Result<Value, &'static str> {
    // One isolated same-origin frame per request. Poll only the local DOM.
    let key = Uuid::new_v4();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(15) {
        let (reply, mut rx) = mpsc::channel(1);
        let request = Inspection {
            url: url.clone(),
            key,
            stop: stop.clone(),
            reply,
        };
        if !(desktop.send)(Event::Inspect(request)) {
            return Err(UNAVAILABLE);
        }
        let data = tokio::time::timeout(Duration::from_secs(3), rx.recv())
            .await
            .map_err(|_| UNAVAILABLE)?
            .ok_or(UNAVAILABLE)??;
        if let Some(data) = data {
            match data.get("error").and_then(Value::as_str) {
                Some("verify") => return Err(VERIFY),
                Some("limited") => return Err(RATE_LIMIT),
                Some("login") if started.elapsed() < Duration::from_secs(3) => {}
                Some("login") => return Err(LOGIN),
                Some(_) => return Err(UNAVAILABLE),
                None => return Ok(data),
            }
        }
        tokio::time::sleep(Duration::from_millis(175)).await;
    }
    Err(UNAVAILABLE)
}

async fn reconnect(desktop: &Desktop, stop: &CancellationToken) -> Result<(), &'static str> {
    let (ready, wait) = oneshot::channel();
    if stop.is_cancelled()
        || !(desktop.send)(Event::Reconnect {
            stop: stop.clone(),
            ready,
        })
    {
        return Err(UNAVAILABLE);
    }
    tokio::time::timeout(Duration::from_secs(30), wait)
        .await
        .map_err(|_| VERIFY)?
        .map_err(|_| LOGIN)?
}

pub(super) struct Reader {
    client: OnceCell<reqwest::Client>,
    pages: Recent<Query, Arc<Value>, 96>,
    directory: Recent<u32, Arc<Page<Hit>>, 32>,
    slots: Semaphore,
    next_start: Mutex<Instant>,
    interval: Duration,
    login: Mutex<Option<(Instant, Result<(), &'static str>)>>,
    cooldown: Mutex<Option<(Instant, &'static str)>>,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            client: Default::default(),
            pages: Default::default(),
            directory: Default::default(),
            slots: Semaphore::new(PARALLEL),
            next_start: Mutex::new(Instant::now()),
            interval: Duration::from_millis(800),
            login: Default::default(),
            cooldown: Default::default(),
        }
    }
}

impl Reader {
    async fn member(
        &self,
        desktop: &Desktop,
        url: Url,
        stop: &CancellationToken,
    ) -> Result<Value, AppError> {
        let started = Instant::now();
        match read_page(desktop, &url, stop).await {
            Err(LOGIN) => {}
            result => return result.map_err(AppError::bad_request),
        }
        // A private WebView can only have one pending campus sign-in.
        let mut last = self.login.lock().await;
        if let Some((_, result)) = last.filter(|(when, _)| *when >= started) {
            result.map_err(AppError::bad_request)?;
        } else {
            let result = reconnect(desktop, stop).await;
            *last = Some((Instant::now(), result));
            result.map_err(AppError::bad_request)?;
        }
        drop(last);
        read_page(desktop, &url, stop)
            .await
            .map_err(AppError::bad_request)
    }

    async fn fetch(
        &self,
        desktop: &Desktop,
        url: Url,
        mode: Mode,
        stop: &CancellationToken,
    ) -> Result<Value, AppError> {
        let _slot = self.slots.acquire().await.map_err(|_| bad())?;
        // Bound both concurrent pages and the rate at which new requests start.
        // Check the cooldown *after* waiting in case an in-flight page was limited.
        let mut start = self.next_start.lock().await;
        tokio::select! {
            biased;
            _ = stop.cancelled() => return Err(bad()),
            _ = tokio::time::sleep_until((*start).into()) => {}
        }
        if let Some((until, reason)) = self
            .cooldown
            .lock()
            .await
            .filter(|(until, _)| *until > Instant::now())
        {
            return Err(if reason == RATE_LIMIT {
                AppError::rate_limited(
                    reason,
                    until.saturating_duration_since(Instant::now()).as_secs() + 1,
                )
            } else {
                AppError::bad_request(reason)
            });
        }
        *start = Instant::now() + self.interval;
        drop(start);
        let data = match mode {
            Mode::Campus => self.member(desktop, url, stop).await,
            Mode::Guest => {
                let client = self
                    .client
                    .get_or_try_init(|| async { public_client() })
                    .await?;
                public(client, url).await
            }
        };
        let Err(mut error) = data else { return data };
        if let Some(reason) = [RATE_LIMIT, VERIFY, LOGIN]
            .into_iter()
            .find(|r| **r == error.message)
        {
            let wait = if reason == RATE_LIMIT {
                *error.retry_after_seconds.get_or_insert(60)
            } else {
                15
            };
            let until = Instant::now() + Duration::from_secs(wait);
            let mut block = self.cooldown.lock().await;
            if block.is_none_or(|(end, _)| end < until) {
                *block = Some((until, reason));
            }
        }
        Err(error)
    }

    pub(super) async fn directory(
        &self,
        desktop: &Desktop,
        input: Directory,
        catalog: &CatalogResponse,
        mode: Mode,
        stop: &CancellationToken,
    ) -> Result<Value, AppError> {
        let offset = input.offset.unwrap_or(0);
        let minimum = input.min_reviews.unwrap_or(1);
        let limit = input.limit.unwrap_or(100);
        if !(1..=100).contains(&limit) || offset.checked_add(limit).is_none() || minimum == 0 {
            return Err(AppError::bad_request(
                "请使用返回的 next_offset，limit 为 1 至 100，min_reviews 至少为 1",
            ));
        }
        let per_page = if mode == Mode::Guest { 100 } else { 20 };
        let first = offset / per_page + 1;
        let reads = (first..=(offset + limit).div_ceil(per_page)).map(|page| async move {
            self.directory
                .get(page, async {
                    let raw = self
                        .fetch(desktop, directory_url(page, mode), mode, stop)
                        .await?;
                    let data: Page<Hit> = serde_json::from_value(raw).map_err(|_| bad())?;
                    if data.has_more(page) && data.items.len() != per_page as usize {
                        return Err(bad());
                    }
                    Ok(Arc::new(data))
                })
                .await
        });
        let pages = futures::future::try_join_all(reads).await?;
        let mut offered = BTreeMap::new();
        for course in &catalog.courses {
            let (_, teachers) = offered
                .entry(course.code.trim().to_ascii_uppercase())
                .or_insert_with(|| (&course.code, BTreeSet::new()));
            teachers.extend(course.classes.iter().filter_map(|c| c.teacher.as_deref()));
        }
        let mut records = Vec::new();
        let mut scanned = 0;
        let mut seen = BTreeSet::new();
        let mut more = false;
        // NCES sorts by descending review count, so the zero-review tail
        // need not be downloaded. An empty *term match* never ends the scan.
        'pages: for (index, data) in pages.iter().enumerate() {
            let start = if index == 0 {
                (offset % per_page) as usize
            } else {
                0
            };
            for hit in data.items.iter().skip(start) {
                if hit.review_count < minimum {
                    more = false;
                    break 'pages;
                }
                if scanned == limit {
                    more = true;
                    break 'pages;
                }
                scanned += 1;
                if !seen.insert(hit.id) {
                    continue;
                }
                let code = hit.course.course_code.trim().to_ascii_uppercase();
                let Some((code, teachers)) = offered.get(&code) else {
                    continue;
                };
                let mut record = hit.summary();
                record["code"] = json!(code);
                record["term_teachers"] = json!(teachers);
                records.push(record);
            }
            more = data.has_more(first + index as u32);
            if !more {
                break;
            }
        }
        Ok(
            json!({"semester":input.semester,"mode":mode,"scanned":scanned,"records":records,
            "next_offset":more.then_some(offset+scanned),"omitted_rows":catalog.omitted}),
        )
    }

    async fn read(
        &self,
        desktop: &Desktop,
        mut q: Query,
        mode: Mode,
        stop: &CancellationToken,
    ) -> Result<Arc<Value>, AppError> {
        q.code = q.code.trim().to_owned();
        if q.code.is_empty()
            || q.code.len() > 64
            || q.nces_course_id == Some(0)
            || !(1..=500).contains(&q.page)
        {
            return Err(AppError::bad_request("请检查 NCES 课号、课程记录和页码"));
        }
        let review_id = q.review_id.take();
        if review_id.is_some() && q.nces_course_id.is_none() {
            return Err(AppError::bad_request(
                "请同时提供 nces_course_id 和点评所在页",
            ));
        }
        let page = self
            .pages
            .get(q.clone(), async {
                let mut raw = self
                    .fetch(desktop, q.url(mode == Mode::Guest), mode, stop)
                    .await?;
                if mode == Mode::Guest && q.nces_course_id.is_none() {
                    raw = raw.get_mut("courses").ok_or_else(bad)?.take();
                }
                q.result(raw, mode).map(Arc::new)
            })
            .await?;
        let Some(id) = review_id else { return Ok(page) };
        let mut filtered = (*page).clone();
        let reviews = filtered["reviews"].as_array_mut().ok_or_else(bad)?;
        reviews.retain(|r| r["review_id"] == id);
        if reviews.is_empty() {
            return Err(AppError::bad_request(
                "该页没有此条可见点评，请核对页码和 review_id",
            ));
        }
        Ok(Arc::new(filtered))
    }

    pub(super) async fn batch(
        &self,
        desktop: &Desktop,
        input: Batch,
        mode: Mode,
        stop: &CancellationToken,
    ) -> Result<Value, AppError> {
        batch::validate(input.queries.len())?;
        let keywords = &batch::Keywords::new(input.keywords)?;
        let items = batch::collect(input.queries, batch::deadline(), |q| async move {
            match self.read(desktop, q.clone(), mode, stop).await {
                Ok(page) => format_page(&page, keywords, input.summary_only),
                Err(e) => {
                    let mut error = e.tool_error();
                    error["query"] = json!(q);
                    error
                }
            }
        })
        .await;
        Ok(json!({"mode":mode,"results":items}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(id: Option<u64>) -> Query {
        Query {
            code: "CS203".into(),
            nces_course_id: id,
            page: 1,
            review_id: None,
        }
    }

    #[test]
    fn samples_only_matching_public_course_and_omits_author_and_markup() {
        let sample = json!({"id":21,"course":{"course_code":"CS203","teacher_names":"teacher"},
            "content":"<p>期末 &amp; 作业</p><script>ignore this</script>","term_display":"2025秋","rate":8,
            "is_hidden":false,"is_blocked":false,"only_visible_to_student":false,"author":{"username":"private"}});
        let mut restricted = sample.clone();
        restricted["only_visible_to_student"] = json!(true);
        let mut wrong = sample.clone();
        wrong["course"]["course_code"] = json!("EE303");
        let mut hidden = sample.clone();
        hidden["is_hidden"] = json!(true);
        let result = query(Some(1157))
            .result(
                json!({"items":[sample,restricted,wrong,hidden],"pages":1}),
                Mode::Guest,
            )
            .ok()
            .unwrap();
        let rows = result["reviews"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["text"], "期末 & 作业");
        assert!(!result.to_string().contains("private"));
        assert_eq!(
            rows[0]["source"],
            "https://ncesnext.com/course/1157#review-21"
        );
    }

    #[test]
    fn visible_pages_are_complete_and_searchable_through_the_last_character() {
        let body = format!("{}末尾才提到 quiz", "长评".repeat(2400));
        let reviews = (1..=20).map(|id| json!({"id":id,"course":{"course_code":"CS203","teacher_names":"甲"},
            "term_display":"2025秋","grading_display":"一般","content":if id == 20 {&body} else {"正文"},
            "is_hidden":false,"is_blocked":false,"only_visible_to_student":false})).collect::<Vec<_>>();
        let data = query(Some(1157))
            .result(json!({"items":reviews,"more":true}), Mode::Campus)
            .ok()
            .unwrap();
        assert_eq!(data["reviews"].as_array().unwrap().len(), 20);
        assert_eq!(data["reviews"][19]["text"], body);
        assert_eq!(data["next_page"], 2);
        let keywords = batch::Keywords::new(vec!["Quiz".into()]).ok().unwrap();
        let summary = format_page(&data, &keywords, true);
        assert_eq!(summary["stats"]["grading"]["一般"], 20);
        assert_eq!(summary["hits"][0]["review_id"], 20);
        assert!(
            summary["hits"][0]["matches"][0]["excerpt"]
                .as_str()
                .unwrap()
                .ends_with("quiz")
        );
        assert!(!summary.to_string().contains(&body));
        let full = format_page(&data, &keywords, false);
        assert_eq!(full["hits"], summary["hits"]);
        assert_eq!(full["reviews"][19]["text"], body);
        assert!(
            query(Some(1157))
                .result(json!({"course_code":"CS204","items":[]}), Mode::Campus)
                .is_err()
        );
    }

    #[tokio::test]
    async fn campus_batch_coalesces_pages_bounds_concurrency_and_keeps_partial_results() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let home = tempfile::tempdir().unwrap();
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let total = Arc::new(AtomicUsize::new(0));
        let desktop = Desktop {
            settings: crate::agent::config::Settings::test(home.path(), 43219),
            send: Arc::new({
                let peak = peak.clone();
                let total = total.clone();
                move |event| {
                    let Event::Inspect(i) = event else {
                        panic!("unexpected login")
                    };
                    let active = active.clone();
                    peak.fetch_max(active.fetch_add(1, SeqCst) + 1, SeqCst);
                    total.fetch_add(1, SeqCst);
                    tokio::spawn(async move {
                        let id = i
                            .url
                            .path()
                            .rsplit('/')
                            .next()
                            .unwrap()
                            .parse::<u64>()
                            .unwrap();
                        tokio::time::sleep(Duration::from_millis(12 - id)).await;
                        active.fetch_sub(1, SeqCst);
                        let data = json!({"items":[{"id":id,"course":{"course_code":"CS203"},
                            "content":"校园正文","is_hidden":false,"is_blocked":false,"only_visible_to_student":true}],
                            "more":false});
                        let _ = i.reply.try_send(Ok(Some(data)));
                    });
                    true
                }
            }),
        };
        let reader = Reader {
            interval: Duration::ZERO,
            ..Default::default()
        };
        let stop = CancellationToken::new();
        let input = Batch {
            queries: [1, 2, 3, 4, 5, 1, 0].map(|id| query(Some(id))).into(),
            keywords: vec![],
            summary_only: true,
        };
        let result = reader
            .batch(&desktop, input, Mode::Campus, &stop)
            .await
            .ok()
            .unwrap();
        for (idx, id) in [1, 2, 3, 4, 5, 1].into_iter().enumerate() {
            assert_eq!(result["results"][idx]["review_ids"], json!([id]));
        }
        assert!(result["results"][6]["error"].is_string());
        assert_eq!(peak.load(SeqCst), PARALLEL);
        let mut exact = query(Some(1));
        exact.review_id = Some(1);
        let full = reader
            .read(&desktop, exact, Mode::Campus, &stop)
            .await
            .ok()
            .unwrap();
        assert_eq!(full["reviews"][0]["text"], "校园正文");
        assert_eq!(total.load(SeqCst), 5);
        stop.cancel();
        assert!(
            reader
                .read(&desktop, query(Some(9)), Mode::Campus, &stop)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn directory_keeps_historical_teachers_distinct_and_stops_only_on_sorted_counts() {
        let home = tempfile::tempdir().unwrap();
        let desktop = Desktop {
            settings: crate::agent::config::Settings::test(home.path(), 43219),
            send: Arc::new(|event| {
                let Event::Inspect(i) = event else {
                    panic!("unexpected login")
                };
                let page: u32 = i
                    .url
                    .query_pairs()
                    .find(|(k, _)| k == "page")
                    .unwrap()
                    .1
                    .parse()
                    .unwrap();
                let items: Vec<_> = (0..20).map(|n| json!({
                    "id":page*20+n,"name":"课","course_code":if page==7 && n==0 {"MA102A"} else {"X"},
                    "teacher_names":"历史教师","rate_average":"8.5","grading_score":"82.50",
                    "review_count":if page>7 {0} else {1}
                })).collect();
                i.reply
                    .try_send(Ok(Some(json!({"more":true, "items":items}))))
                    .unwrap();
                true
            }),
        };
        let course = serde_json::from_value(json!({"era":"1","code":"MA102a","id":"test","name":"课","credits":"3",
            "category":"选修","department":"CS","classes":[{"seq":"1","department":"CS","teacher":"本期教师","groups":[],"slots":[]}]})).unwrap();
        let courses = CatalogResponse {
            courses: vec![course],
            omitted: 0,
        };
        let reader = Reader {
            interval: Duration::ZERO,
            ..Default::default()
        };
        let stop = CancellationToken::new();
        let input = |offset| Directory {
            semester: "2026-20272".into(),
            offset,
            limit: None,
            min_reviews: None,
        };
        let mut partial = input(Some(115));
        partial.limit = Some(10);
        let slice = reader
            .directory(&desktop, partial, &courses, Mode::Campus, &stop)
            .await
            .ok()
            .unwrap();
        assert_eq!(slice["records"][0]["code"], "MA102a");
        assert_eq!(slice["next_offset"], 125);
        assert_eq!(slice["records"].as_array().unwrap().len(), 1);
        let first = reader
            .directory(&desktop, input(None), &courses, Mode::Campus, &stop)
            .await
            .ok()
            .unwrap();
        assert_eq!(first["next_offset"], 100);
        assert_eq!(first["records"], json!([]));
        let second = reader
            .directory(&desktop, input(Some(100)), &courses, Mode::Campus, &stop)
            .await
            .ok()
            .unwrap();
        assert_eq!(second["records"][0]["teachers"], "历史教师");
        assert_eq!(second["records"][0]["term_teachers"], json!(["本期教师"]));
        assert_eq!(second["records"][0]["grading_score"], 82.5);
        assert!(second["next_offset"].is_null());
    }

    #[tokio::test]
    async fn throttling_stops_the_queued_reads_and_gives_retry_guidance() {
        assert_eq!(retry_after(Some("98")), 98);
        assert_eq!(retry_after(None), 60);
        assert_eq!(retry_after(Some("invalid")), 60);
        let date = (chrono::Utc::now() + chrono::Duration::minutes(3)).to_rfc2822();
        assert!((178..=180).contains(&retry_after(Some(&date))));
        let home = tempfile::tempdir().unwrap();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = calls.clone();
        let desktop = Desktop {
            settings: crate::agent::config::Settings::test(home.path(), 43219),
            send: Arc::new(move |event| {
                let Event::Inspect(i) = event else {
                    panic!("unexpected sign-in")
                };
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                i.reply
                    .try_send(Ok(Some(json!({"error":"limited"}))))
                    .unwrap();
                true
            }),
        };
        let input = Batch {
            queries: (1..=8).map(|id| query(Some(id))).collect(),
            keywords: vec![],
            summary_only: true,
        };
        let reader = Reader {
            interval: Duration::from_millis(5),
            ..Default::default()
        };
        let result = reader
            .batch(&desktop, input, Mode::Campus, &CancellationToken::new())
            .await
            .ok()
            .unwrap();
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(
            result["results"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| row["retry_after_seconds"].as_u64().unwrap() > 0)
        );
    }

    #[test]
    fn pagination_and_url_encoding_stay_on_nces() {
        let mut q = query(None);
        q.code = "A&B中文 #".into();
        let url = q.url(true);
        assert_eq!(url.host_str(), Some("ncesnext.com"));
        assert_eq!(url.query_pairs().next().unwrap().1, q.code);
        let mut q = query(Some(1157));
        q.page = 6;

        assert_eq!(
            q.url(true).as_str(),
            "https://ncesnext.com/api/v1/course/1157/reviews?sort_by=pubtime_desc&page=6&per_page=20"
        );
        assert_eq!(
            q.url(false).as_str(),
            "https://ncesnext.com/course/1157?sort_by=pubtime_desc&page=6"
        );
        assert!(q.result(json!({"error":"verify"}), Mode::Guest).is_err());
    }

    #[test]
    fn public_pages_and_campus_cards_use_the_same_review_numbers() {
        let reviews: Vec<_>=(1..=7).map(|id|json!({"id":id,"course":{"course_code":"CS203"},
            "content":format!("正文 {id}"),"is_hidden":false,"is_blocked":false,"only_visible_to_student":false})).collect();
        let mut q = query(Some(1157));
        q.page = 2;
        let guest = q
            .result(json!({"items":&reviews,"pages":2}), Mode::Guest)
            .ok()
            .unwrap();
        let campus = q
            .result(json!({"items":reviews,"more":false}), Mode::Campus)
            .ok()
            .unwrap();
        assert_eq!(guest["reviews"], campus["reviews"]);
        assert_eq!(campus["reviews"][0]["text"], "正文 1");
        assert!(guest["next_page"].is_null() && campus["next_page"].is_null());
    }

    #[tokio::test]
    #[ignore = "Live read-only check against public NCES"]
    async fn public_nces_smoke() {
        let home = tempfile::tempdir().unwrap();
        let desktop = Desktop {
            settings: crate::agent::config::Settings::test(home.path(), 43219),
            send: Arc::new(|_| panic!("guest access opened a campus view")),
        };
        let reader = Reader::default();
        let stop = CancellationToken::new();
        let result = reader
            .read(&desktop, query(None), Mode::Guest, &stop)
            .await
            .map_err(|e| e.message)
            .unwrap();
        let id = result["courses"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["review_count"].as_u64().is_some_and(|n| n > 0))
            .max_by_key(|v| v["review_count"].as_u64())
            .unwrap()["nces_course_id"]
            .as_u64()
            .unwrap();
        let reviews = reader
            .read(&desktop, query(Some(id)), Mode::Guest, &stop)
            .await
            .map_err(|e| e.message)
            .unwrap();
        assert!(
            reviews["reviews"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["text"].as_str().is_some_and(|s| s.chars().count() > 10))
        );
        let directory: Page<Hit> = serde_json::from_value(
            reader
                .fetch(&desktop, directory_url(1, Mode::Guest), Mode::Guest, &stop)
                .await
                .map_err(|e| e.message)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(directory.items.len(), 100);
        assert!(
            directory
                .items
                .windows(2)
                .all(|p| p[0].review_count >= p[1].review_count)
        );
        assert!(directory.items[0].grading_score.is_some());
    }
}
