# CourSys

南方科技大学 TIS 桌面客户端，提供周课表、选课排课和成绩查询。

## 运行

每个平台的发布产物只有一个可执行文件。Linux 和 macOS 下载后如无执行权限，运行 `chmod +x 文件名`。程序使用系统 WebView，Linux 需要安装 WebKitGTK 4.1 和 GTK 3。

窗口图标随程序内置。在 Linux 上，可以把可执行文件放到固定位置后运行一次 `./CourSys --install-desktop`，将启动项和图标添加到当前用户的应用菜单。移动文件后可在新位置重新运行此命令。

## 从源码构建

需要 Rust 稳定版、Node.js 26 和 pnpm。Linux 构建还需要对应的开发文件。

```sh
cd frontend
pnpm install --frozen-lockfile
cd ..
make run
```

`make release` 生成 `target/release/CourSys`，Windows 下为 `CourSys.exe`。程序启动时在本机回环地址分配端口，使用系统 WebView 打开内嵌的前端。

界面、插画和先修表 `backend/resources/prerequisites.json` 随程序一起编译。各学期按课程号共用先修表，覆盖 2024 年秋季至 2027 年春季的课程。新增和变化的要求存入系统缓存下的 `CourSys/prerequisites.json`，清除缓存后仍可使用内嵌记录。开课班组、名额、选课状态和个人课表按学期从 TIS 查询。

修改 `frontend/public/mark.svg` 后运行 `make icons` 更新平台图标，需要 `rsvg-convert` 和 ImageMagick。常规构建直接使用仓库中的图标。

## 使用

- **课表**可以切换教学周，点课程查看时间和教室。列表视图显示学分币，图片按当前教学周导出。
- **选课**支持课程号、课程名、教师和拼音组合搜索。点星期筛选，展开课程查看名额。日历图标可以加入或移出本地候选，课程行上的批量操作仅影响筛选后可见的班组。提交选课另需确认。
- **先修课**在课程行下方展开。勾号表示已通过，同一行用“或”连接的课程任选其一。
- **选课页的排课侧栏**支持拖选不排课时段、合并课程组和指定目标门数。点候选班组或预览中的课程可查看教学班，关闭后保留搜索和筛选。草稿按学期保留到本次登录结束。跨次使用请导出 JSON，导入时需要同学期的第 2 版文件。
- **成绩单**可以点学期绩点筛选课程，点列标题排序。

“我的课表”和“选课”可以分别选择学期。默认按北京时间的月份推算，可在左上角切换。

### 教师标记

点击教学班里的教师姓名，切换**不想选**标记。标记按账号、课程号和教师保存在本机用户数据目录的 `CourSys/marks/`，跨学期生效。排课时自动跳过相应班组，已有草稿保留。手动提交前会提示。在**筛选**中可隐藏这些班组，或点**查看标记**逐项撤销。

### 课程资料

在选课页展开课程，点击**课程大纲**即可在窗口内阅读 PDF、DOC 或 DOCX。文件在本机处理，大小上限为 32 MiB。旧版 DOC 按段落和表格重新排版。需要保留原始版式时，点击右上角的下载图标保存原件。可读取但无法识别的附件也能保存。

点击**课程评价**，选择**访客浏览**或**南科大 CAS 登录**。浮窗按课程号打开 NCES 搜索结果，点任意一条查看该教师或教师组合的课程详情。关闭浮窗即可回到刚才的教学班。

访客每次使用独立的临时会话。选择 CAS 时，CourSys 尝试使用当前学校登录状态。学校或 CRA 要求重新认证或授权时，按页面提示操作。退出 CourSys 后清除评价会话。

## 验证

```sh
cd frontend
pnpm test
pnpm lint
pnpm test:ui
cd ..
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
```

`pnpm test:ui` 会先构建前端，再用本机 Chromium 或 Brave 运行示例数据。可通过 `BROWSER_PATH` 指定浏览器。截图位于 `target/ui/`。Rust 测试通过 ts-rs 生成 `frontend/src/bindings/`。

登录页插画参考南方科技大学网上植物园的[校园风光](https://wszwy.sustech.edu.cn/news-detail/i-27.html)和[校园花展](https://wszwy.sustech.edu.cn/news-detail/i-39.html)。
