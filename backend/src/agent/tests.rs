use super::*;
use crate::api::router::create_router;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::request::Builder,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

const HOST: &str = "127.0.0.1:43219";

fn fixture(
    home: &Path,
    port: u16,
    send: impl Fn(Event) -> bool + Send + Sync + 'static,
) -> (AppState, String) {
    let desktop = Desktop {
        settings: Settings::test(home, port),
        send: Arc::new(send),
    };
    let state = AppState::new(Some(Arc::new(desktop)));
    let token = state.sign_in(reqwest::Client::new(), "test-user".to_string());
    (state, token)
}

fn key(home: &Path) -> String {
    let doc = fs::read_to_string(home.join("config.toml"))
        .unwrap()
        .parse::<toml_edit::DocumentMut>()
        .unwrap();
    doc["mcp_servers"]["coursys"]["http_headers"][config::HEADER]
        .as_str()
        .unwrap()
        .to_owned()
}

fn post(path: &str) -> Builder {
    Request::post(path)
        .header(header::HOST, HOST)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
}

fn desktop(token: &str) -> Builder {
    post("/api/agent")
        .header(header::ORIGIN, format!("http://{HOST}"))
        .header(header::COOKIE, format!("token={token}"))
}

async fn send(router: &Router, req: Builder, body: Value, expected: StatusCode) -> Value {
    let response = router
        .clone()
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
    assert_eq!(status, expected, "{}", String::from_utf8_lossy(&bytes));
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    }
}

async fn rpc(router: &Router, key: &str, method: &str, params: Value) -> Value {
    let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    let data = send(
        router,
        post("/mcp").header(config::HEADER, key),
        body,
        StatusCode::OK,
    )
    .await;
    assert_eq!(data["id"], 1, "{data}");
    data
}

#[tokio::test]
async fn codex_can_discover_and_call_only_student_advice_tools() {
    let home = tempfile::tempdir().unwrap();
    let (state, token) = fixture(home.path(), 43219, |_| panic!("unexpected desktop event"));
    let app = create_router(state.clone());
    let enabled = send(
        &app,
        desktop(&token),
        json!({"enabled":true,"mode":"guest"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(enabled, json!({"enabled":true,"mode":"guest","error":null}));
    let key = key(home.path());
    let info = rpc(
        &app,
        &key,
        "initialize",
        json!({"protocolVersion":"2025-06-18","capabilities":{},
        "clientInfo":{"name":"test","version":"1.0"}}),
    )
    .await;
    assert_eq!(info["result"]["serverInfo"]["name"], "CourSys", "{info}");
    let list = rpc(&app, &key, "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    let mut names = tools
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "get_reviews",
            "get_schedule",
            "get_student_context",
            "get_syllabus",
            "inspect_courses",
            "list_reviewed_courses",
            "preview_plan",
            "search_courses",
            "solve_schedule"
        ]
    );
    for tool in tools {
        assert_eq!(
            tool["annotations"]["readOnlyHint"],
            tool["name"] != "preview_plan"
        );
    }
    for (name, args) in [
        ("preview_plan", json!({"plan_id":"not-an-issued-plan"})),
        ("get_reviews", json!({"queries":[{"code":"","page":0}]})),
        ("search_courses", json!({"semester":"bad"})),
        ("get_reviews", json!({"queries":[]})),
        (
            "get_reviews",
            json!({"queries":[{"code":"X"}],"keywords":[" "]}),
        ),
        (
            "inspect_courses",
            json!({"semester":"2026-20272","include":["classes"],"courses":[{"code":"X"}],"offset":0}),
        ),
    ] {
        let value = rpc(
            &app,
            &key,
            "tools/call",
            json!({"name":name,"arguments":args}),
        )
        .await;
        assert_eq!(value["result"]["isError"], true, "{value}");
        let error = &value["result"]["structuredContent"];
        assert!(
            error["error"].is_string() || error["results"][0]["error"].is_string(),
            "{value}"
        );
    }
    let unknown = rpc(
        &app,
        &key,
        "tools/call",
        json!({"name":"select","arguments":{}}),
    )
    .await;
    assert!(unknown["error"].is_object() || unknown["result"]["isError"] == true);
    state.shutdown();
    assert!(!home.path().join("config.toml").exists());
}

#[tokio::test]
async fn desktop_and_agent_authority_are_disjoint_and_revocable() {
    let home = tempfile::tempdir().unwrap();
    let (state, token) = fixture(home.path(), 43219, |_| false);
    let app = create_router(state.clone());
    let settings = json!({"enabled":true,"mode":"campus"});
    let req = post("/mcp").header(header::COOKIE, format!("token={token}"));
    send(&app, req, json!({}), StatusCode::FORBIDDEN).await;
    let status = send(&app, desktop(&token), settings, StatusCode::OK).await;
    assert_eq!(status["mode"], "campus");
    let first = key(home.path());
    let granted = || post("/mcp").header(config::HEADER, &first);
    send(
        &app,
        granted().header(header::ORIGIN, format!("http://{HOST}")),
        json!({}),
        StatusCode::FORBIDDEN,
    )
    .await;
    send(
        &app,
        post("/mcp").header(header::COOKIE, format!("token={token}")),
        json!({}),
        StatusCode::FORBIDDEN,
    )
    .await;
    let req = post("/api/agent")
        .header(header::ORIGIN, format!("http://{HOST}"))
        .header(config::HEADER, &first);
    send(&app, req, json!({}), StatusCode::UNAUTHORIZED).await;
    let session = state.current_session().unwrap();
    let stop = session
        .agent
        .lock()
        .grant
        .as_ref()
        .unwrap()
        .workspace
        .stop
        .clone();
    let status = send(
        &app,
        desktop(&token),
        json!({"enabled":true,"mode":"guest"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(status["mode"], "guest");
    assert!(stop.is_cancelled());
    assert_eq!(key(home.path()), first);
    state.sign_out(&token);
    send(&app, granted(), json!({}), StatusCode::FORBIDDEN).await;
    let config = home.path().join("config.toml");
    assert!(!config.exists());
    state.sign_in(reqwest::Client::new(), "other-user".into());
    assert!(!config.exists());
    let token = state.sign_in(reqwest::Client::new(), "test-user".into());
    assert_ne!(key(home.path()), first);
    send(&app, granted(), json!({}), StatusCode::FORBIDDEN).await;
    let status = send(
        &app,
        desktop(&token),
        json!({"enabled":false,"mode":"guest"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(status["enabled"], false);
    assert!(!config.exists());
    state.sign_in(reqwest::Client::new(), "test-user".into());
    assert!(!config.exists());
}

#[tokio::test]
async fn choosing_campus_does_not_enable_mcp_or_fall_back_to_guest() {
    let home = tempfile::tempdir().unwrap();
    let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
    let (state, token) = fixture(home.path(), 43219, move |event| {
        match event {
            Event::Inspect(i) => {
                tx.send("read").unwrap();
                i.run(None);
            }
            Event::Reconnect { ready, .. } => {
                tx.send("connect").unwrap();
                ready.send(Ok(())).unwrap();
            }
            _ => panic!("unexpected event"),
        }
        true
    });
    let app = create_router(state.clone());
    let config = home.path().join("config.toml");
    let pref = json!({"enabled":false,"mode":"campus"});
    let value = send(&app, desktop(&token), pref, StatusCode::OK).await;
    assert_eq!(value["mode"], "campus");
    assert!(!config.exists());
    let token = state.sign_in(reqwest::Client::new(), "test-user".into());
    let user = state.current_session().unwrap();
    assert_eq!(user.agent.lock().status().mode, Mode::Campus);
    assert!(!config.exists());
    send(
        &app,
        desktop(&token),
        json!({"enabled":true,"mode":"campus"}),
        StatusCode::OK,
    )
    .await;
    let grant = key(home.path());
    assert!(events.is_empty());
    let result = rpc(
        &app,
        &grant,
        "tools/call",
        json!({"name":"get_reviews","arguments":{"queries":[{"code":"CS203"}]}}),
    )
    .await;
    for step in ["read", "connect", "read"] {
        assert_eq!(events.try_recv().unwrap(), step);
    }
    assert!(events.is_empty());
    assert_eq!(result["result"]["isError"], true);
    assert!(
        result["result"]["structuredContent"]["results"][0]["error"]
            .as_str()
            .unwrap()
            .contains("登录 NCES")
    );
    user.tis.expire();
    send(
        &app,
        post("/mcp").header(config::HEADER, grant),
        json!({}),
        StatusCode::FORBIDDEN,
    )
    .await;
    assert!(!config.exists());
}

async fn mock_tis() -> String {
    use std::io::{Cursor, Write};
    let row = |code: &str, name: &str, n: &str, when: &str, teacher: &str| {
        json!({
            "kxh":n,"pylx":"1","kcdm":code,"kcmc":name,"xf":"3","kclbmc":"专业课","kkyxmc":"测试学院",
            "kcid":format!("course-{code}"),"dgjsmc":teacher,"pkjgmx":format!("<p>1-16周,星期{when} 测试教室</p>"),
            "id":format!("{code}-{n}"),"bksrl":"40","bksyxrlrs":"15"
        })
    };
    let rows = [
        row("CS203", "数据结构", "001", "一第1-2节", "甲老师"),
        row("CS203", "数据结构", "002", "三第3-4节", "乙老师"),
        row("CS208", "算法分析", "001", "二第3-4节", "甲老师"),
        row("PHY105", "大学物理实验", "001", "四第5-6节", "丙老师"),
        row("MA213", "概率论", "001", "五第3-4节", "丁老师"),
    ];
    let data = json!({"rwList":{"pages":1,"list":rows}});
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    let document = format!(
        "<w:document><w:p><w:t>作业 40%，期末 60%{}记分方式 ☑ A. 十三级等级制 □ B. 二级记分制</w:t></w:p></w:document>",
        "课".repeat(8100)
    );
    zip.write_all(document.as_bytes()).unwrap();
    let file = zip.finish().unwrap().into_inner();
    let mock=Router::new().fallback(move |uri:axum::http::Uri, body:String| {
        let data=data.clone();
        let file=file.clone();
        async move {
            Json(match uri.path() {
                "/UserManager/queryxsxx"=>json!({"PYLX":"1","NJMC":"2025","YXMC":"测试学院","ZYMC":"计算机","XM":"not-exposed"}),
                "/Xsxktz/queryRwxxcxList"=>data,
                "/Xsxk/queryYxkc" if body.contains("p_xq=2") => json!({"yxkcList":[
                    {"kxh":"001","kcdm":"CS203","kcmc":"数据结构","xf":"3","kclbmc":"专业课","kkyxmc":"学院","id":"enrolled","sxbj":"1","jfzlbmc":"十三级制"},
                    {"kxh":"001","kcdm":"MA211","kcmc":"未生效","xf":"3","kclbmc":"专业课","kkyxmc":"学院","id":"inactive","sxbj":"0"}
                ],"xkgzszList":[]}),
                "/Xsxk/queryYxkc"=>json!({"yxkcList":[],"xkgzszList":[]}),
                "/cjgl/grcjcx/grcjcx"=>json!({"content":{"list":[{"kcdm":"CS109","kcmc":"编程基础","xscj":"A","xnxq":"2025-20261","kclb":"专业课","xf":3,"yxmc":"测试学院"}]}}),
                "/kck/kcxxwh/downFj"=>return file.into_response(),
                "/component/online"=>json!({}),
                _=>return StatusCode::NOT_FOUND.into_response(),
            }).into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });
    format!("http://{host}")
}

#[tokio::test]
#[ignore = "Requires a loopback socket for a simulated school server"]
async fn advice_from_a_simulated_school_reaches_the_preview_queue() {
    let home = tempfile::tempdir().unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (state, token) = fixture(home.path(), 43219, move |event| tx.send(event).is_ok());
    state
        .current_session()
        .unwrap()
        .tis
        .test_origin
        .set(mock_tis().await)
        .unwrap();
    let app = create_router(state.clone());
    send(
        &app,
        desktop(&token),
        json!({"enabled":true,"mode":"guest"}),
        StatusCode::OK,
    )
    .await;
    let key = key(home.path());
    let call = |name: &str, args: Value| {
        rpc(
            &app,
            &key,
            "tools/call",
            json!({"name":name,"arguments":args}),
        )
    };
    let response = call("get_student_context", json!({"include_completed":true})).await;
    assert_eq!(
        response["result"]["structuredContent"]["completed_codes"],
        json!(["CS109"]),
        "{response}"
    );
    assert!(!response.to_string().contains("not-exposed"));
    let q = json!({"semester":"2026-20271","code":"CS203"});
    let response = call(
        "search_courses",
        json!({"semester":"2026-20271","query":"数据 乙老师"}),
    )
    .await;
    assert_eq!(
        response["result"]["structuredContent"]["total"], 1,
        "{response}"
    );
    let compact = call(
        "search_courses",
        json!({"semester":"2026-20271","compact":true,"limit":2}),
    )
    .await;
    let compact = &compact["result"]["structuredContent"];
    assert_eq!(compact["next_offset"], 2);
    assert!(compact["courses"][0].get("teachers").is_none());
    let scan = call(
        "inspect_courses",
        json!({"semester":"2026-20271","courses":[{"code":"CS203","course_id":"course-CS203"},{"code":"DOES_NOT_EXIST"},{"code":"MA213"}],
        "include":["classes","prerequisites","syllabus"],
        "keywords":["十三级"], "assume_passed":{"codes":[" cs109 ","CS109"]}}),
    )
    .await;
    let data = &scan["result"]["structuredContent"];
    assert_eq!(data["results"][0]["classes"].as_array().unwrap().len(), 2);
    assert_eq!(
        data["results"][0]["prerequisites"]["status"], "met",
        "{data}"
    );
    assert_eq!(
        data["results"][0]["syllabus"]["grading"]["system"],
        "letter"
    );
    assert!(
        data["results"][0]["syllabus"]["matches"][0]["offset"]
            .as_u64()
            .unwrap()
            > 8000
    );
    assert!(data["results"][1]["error"].is_string());
    assert_eq!(data["results"][2]["code"], "MA213");
    assert_eq!(data["assumed_passed_codes"], json!(["CS109"]));
    let whole = call(
        "inspect_courses",
        json!({"semester":"2026-20271","offset":1,"limit":2,"include":["classes"]}),
    )
    .await;
    assert_eq!(
        whole["result"]["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(whole["result"]["structuredContent"]["next_offset"], 3);
    let assume = json!({"semester":"2025-20262"});
    let scan = call(
        "inspect_courses",
        json!({"semester":"2026-20271","courses":[{"code":"CS208"}],
        "include":["prerequisites"],"assume_passed":assume}),
    )
    .await;
    let data = &scan["result"]["structuredContent"];
    assert_eq!(data["assumed_passed_codes"], json!(["CS203"]), "{data}");
    assert_eq!(data["results"][0]["prerequisites"]["status"], "assumed");
    let what_if = call(
        "solve_schedule",
        json!({"semester":"2026-20271","required":["CS208"],"assume_passed":assume}),
    )
    .await;
    let data = &what_if["result"]["structuredContent"];
    assert_eq!(data["prerequisites_assumed"], json!(["CS208"]));
    assert_eq!(data["plans"][0]["courses"][0]["code"], "CS208");
    let strict = call(
        "solve_schedule",
        json!({"semester":"2026-20271","required":["CS208"]}),
    )
    .await;
    assert_eq!(strict["result"]["structuredContent"]["plans"], json!([]));
    assert_eq!(
        strict["result"]["structuredContent"]["excluded_reasons_by_code"]["CS208"],
        json!(["缺少先修"])
    );
    let document = call("get_syllabus", q).await;
    let first = &document["result"]["structuredContent"];
    assert!(first["text"].as_str().unwrap().contains("期末 60%"));
    assert_eq!(first["next_offset"], 8000);
    assert_eq!(first["grading"]["system"], "letter");
    let next = call(
        "get_syllabus",
        json!({"semester":"2026-20271","code":"CS203","offset":8000}),
    )
    .await;
    assert!(
        next["result"]["structuredContent"]["text"]
            .as_str()
            .unwrap()
            .contains("十三级")
    );
    let schedule = call("get_schedule", json!({"semester":"2026-20271"})).await;
    assert_eq!(
        schedule["result"]["structuredContent"]["schedule"]["courses"],
        json!([]),
        "{schedule}"
    );
    let result=call("solve_schedule",json!({"semester":"2026-20271","required":["CS203"],"electives":[{"courses":["PHY105","MA213"],"choose":1}],
        "preferences":{"avoid_early_morning":1.0,"prefer_free_friday":0.6},"top_k":1})).await;
    let data = &result["result"]["structuredContent"];
    assert_eq!(data["feasible"], 4, "{result}");
    let id = &data["plans"][0]["plan_id"];
    let preview = call("preview_plan", json!({"plan_id":id})).await;
    assert_eq!(
        preview["result"]["structuredContent"]["enrolled"], false,
        "{preview}"
    );
    let Event::Preview { plan, stop } = rx.try_recv().unwrap() else {
        panic!("expected preview")
    };
    assert_eq!(plan["ids"], json!(["CS203-002", "PHY105-001"]));
    state.shutdown();
    assert!(stop.is_cancelled());
}
