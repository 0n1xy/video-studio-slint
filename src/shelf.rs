// Phần còn lại của State: kho kịch bản, đổi / chuyển dự án, API key kho ảnh, xuất file.
use crate::library;
use crate::project::{self, Moved};
use crate::scripts::{self, Info};
use crate::{App, Background, LibRow, MdBlock, Pending, ScriptItem, Scripts, Side, State, side, tools};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

fn items(list: &[Info]) -> Vec<ScriptItem> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    list.iter()
        .map(|i| {
            let sub = if i.template { format!("Kịch bản mẫu · {} video đã làm", i.count) } else { format!("{} · {}", i.name.rsplit('/').next().unwrap_or(&i.name), library::ago_text(now, i.modified)) };
            ScriptItem { name: i.name.as_str().into(), title: i.title.as_str().into(), sub: sub.into(), template: i.template }
        })
        .collect()
}

impl State {
    // ---------- Kho kịch bản ----------
    pub fn render_scripts(&mut self, app: &App) {
        let root = self.root("scripts");
        let ui = app.global::<Scripts>();
        let text = if self.script_open.is_empty() {
            None
        } else {
            match scripts::read(&root, &self.script_open) {
                Ok(t) => Some(t),
                Err(x) => {
                    self.script_open.clear(); // file đã bị xoá hay đổi tên: về danh sách
                    self.toast(app, x, true);
                    None
                }
            }
        };
        let Some(text) = text else {
            ui.set_items(model(items(&scripts::list(&root))));
            ui.set_view("".into());
            return;
        };
        let name = self.script_open.clone();
        let folder = scripts::folder_of(&name);
        let template = name == format!("{folder}/kich-ban.md");
        ui.set_blocks(model(scripts::blocks(&text).into_iter().map(|(kind, text)| MdBlock { kind: kind.into(), text: text.into() }).collect()));
        ui.set_videos(model(if template { items(&scripts::videos(&root, folder)) } else { Vec::new() }));
        ui.set_back_label(if template || folder.is_empty() { "← Danh sách" } else { "← Kịch bản mẫu" }.into());
        ui.set_view(if template { "template" } else { "single" }.into());
    }

    pub fn open_script(&mut self, app: &App, name: String) {
        // sang mẫu khác thì bỏ chủ đề đang gõ dở cho mẫu trước
        if scripts::folder_of(&name) != scripts::folder_of(&self.script_open) {
            app.global::<Scripts>().set_topic("".into());
            app.global::<Scripts>().set_content("".into());
        }
        self.script_open = name;
        self.render_scripts(app);
    }

    pub fn script_back(&mut self, app: &App) {
        let folder = scripts::folder_of(&self.script_open).to_string();
        let template = format!("{folder}/kich-ban.md");
        // từ một nội dung quay về trang mẫu; từ trang mẫu hoặc kịch bản lẻ quay về danh sách
        self.script_open = if !folder.is_empty() && self.script_open != template { template } else { String::new() };
        self.render_scripts(app);
    }

    pub fn create_from_script(&mut self, app: &App) {
        let ui = app.global::<Scripts>();
        let (topic, content) = (ui.get_topic().trim().to_string(), ui.get_content().trim().to_string());
        let folder = scripts::folder_of(&self.script_open).to_string();
        if folder.is_empty() {
            return;
        }
        if topic.is_empty() {
            return self.toast(app, "Nhập chủ đề cho video mới trước nhé.", true);
        }
        let shown = format!("Tạo video mới từ kịch bản mẫu, chủ đề: {topic}{}", if content.is_empty() { "" } else { "\n(kèm nội dung của bạn)" });
        if self.ask_claude(app, scripts::new_video_prompt(&folder, &topic, &content), shown) {
            ui.set_topic("".into());
            ui.set_content("".into());
        }
    }

    pub fn redo_script(&mut self, app: &App) {
        if self.script_open.is_empty() {
            return;
        }
        let name = self.script_open.clone();
        let file = name.rsplit('/').next().unwrap_or(&name).to_string();
        self.ask_claude(app, scripts::rebuild_prompt(&name), format!("Dựng lại video từ kịch bản: {file}"));
    }

    // ---------- Xuất file ----------
    pub fn export_file(&mut self) {
        let Some(sel) = self.selected.clone() else { return };
        let src = self.root(sel.root).join(&sel.rel);
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let tx = self.background.0.clone();
        std::thread::spawn(move || {
            if let Some(dest) = rfd::FileDialog::new().set_title("Xuất file").set_file_name(name).save_file() {
                let _ = tx.send(Background::Exported(project::export_copy(&src, &dest).map(|()| dest)));
            }
        });
    }

    pub fn exported(&mut self, app: &App, result: Result<PathBuf, String>) {
        match result {
            Ok(dest) => {
                let mut select = std::ffi::OsString::from("/select,");
                select.push(&dest);
                let _ = std::process::Command::new("explorer").arg(select).spawn();
                self.toast(app, format!("Đã xuất: {}", dest.display()), false);
            }
            Err(x) => self.toast(app, x, true),
        }
    }

    // ---------- Kho ảnh ----------
    pub fn ask_image_key(&mut self, app: &App) {
        let has = project::pixabay_key_path(&crate::config_dir()).is_file();
        let title = if has { "Đã có API key Pixabay. Dán key mới để thay" } else { "Dán API key Pixabay (miễn phí tại pixabay.com/api/docs)" };
        self.ask(app, Pending::ImageKey, "text", title.into(), "Key chỉ lưu trên máy này, ngoài thư mục dự án. App không hiện lại key.", "", "Lưu");
        app.set_dialog_secret(true);
    }

    pub fn save_image_key(&mut self, app: &App, key: &str) {
        match project::save_pixabay_key(&crate::config_dir(), key) {
            Ok(()) => self.toast(app, "Đã lưu key. Khi cần ảnh, Claude sẽ tự lấy từ Pixabay.", false),
            Err(x) => self.toast(app, x, true),
        }
    }

    // ---------- Đổi / chuyển dự án ----------
    fn busy_for_switch(&mut self, app: &App) -> bool {
        let busy = self.side.run.is_some() || self.tools.job.is_some();
        if busy {
            self.toast(app, "Đang có việc chạy, chờ xong hoặc bấm Dừng rồi mới đổi dự án.", true);
        }
        busy
    }

    pub fn pick_project(&mut self, app: &App) {
        if self.busy_for_switch(app) {
            return;
        }
        let tx = self.background.0.clone();
        std::thread::spawn(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Chọn hoặc tạo thư mục dự án").pick_folder() {
                let _ = tx.send(Background::ProjectPicked(dir));
            }
        });
    }

    pub fn project_picked(&mut self, app: &App, dir: PathBuf) {
        if dir == self.project {
            return self.toast(app, "Đây là dự án đang mở.", false);
        }
        let checked = outside_test(&dir).and_then(|()| project::check_target(&dir));
        if !self.report(app, checked) || !app.get_dialog().is_empty() {
            return;
        }
        let option = |rel: &str, name: &str| LibRow { rel: rel.into(), name: name.into(), ..Default::default() };
        app.set_folders(model(vec![option("move", "Chuyển dữ liệu sang đây (thư mục phải trống)"), option("use", "Chỉ dùng thư mục này, không chuyển")]));
        let message = format!("Thư mục mới: {}\n\nChuyển: chép thư viện, video, kịch bản, đánh dấu và giọng riêng; thư mục cũ giữ nguyên. Môi trường giọng đọc và node_modules không chép, sẽ tự cài lại khi dùng.", dir.display());
        self.ask(app, Pending::ChangeProject(dir), "pick", "Đổi thư mục dự án".into(), &message, "", "");
    }

    pub fn change_project(&mut self, app: &App, dir: PathBuf, choice: &str) {
        if self.busy_for_switch(app) {
            return;
        }
        match choice {
            "use" => self.switch_project(app, dir),
            // chặn Claude trong lúc chép, để dữ liệu không đổi giữa chừng
            "move" => {
                if self.start_job(app, "Đang chuyển dữ liệu sang thư mục mới, có thể vài phút. Đừng đóng app.", true) {
                    let from = self.project.clone();
                    let tx = self.background.0.clone();
                    std::thread::spawn(move || {
                        let result = project::move_data(&from, &dir);
                        let _ = tx.send(Background::DataMoved(dir, result));
                    });
                }
            }
            _ => {}
        }
    }

    pub fn data_moved(&mut self, app: &App, dir: PathBuf, result: Result<Moved, String>) {
        self.end_job(app);
        match result {
            Ok(m) => {
                let skipped = if m.skipped.is_empty() { String::new() } else { format!(" Không chép (tự cài lại khi cần): {}.", m.skipped.join(", ")) };
                self.switch_project(app, dir);
                self.toast(app, format!("Đã chép {} file ({} MB). Thư mục cũ còn nguyên, xoá khi bạn đã kiểm tra.{skipped}", m.files, m.bytes / 1_048_576), false);
                // thông báo quan trọng và dài: để đủ lâu cho đọc
                self.toast_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(20));
            }
            // chép dở thì dự án vẫn là thư mục cũ
            Err(x) => self.toast(app, format!("{x} Dự án vẫn là thư mục cũ; thư mục mới có thể còn file chép dở."), true),
        }
    }

    pub fn switch_project(&mut self, app: &App, dir: PathBuf) {
        let ready = prepare(&dir);
        if !self.report(app, ready) {
            return;
        }
        self.flush_studio(app);
        self.select(app, None);
        self.project = dir;
        self.ready = Ok(());
        self.side = side::SideState::new(&self.project);
        self.tools = tools::ToolState::new();
        self.studio = crate::studio::StudioState::new(&self.project);
        self.script_open.clear();
        self.open.clear();
        self.folder.clear();
        self.init_side(app);
        self.init_tools(app);
        self.init_studio(app);
        self.load_studio(app);
        app.global::<Side>().set_tab("marks".into());
        app.set_project(self.project.display().to_string().into());
        let saved = project::save_config(&crate::config_dir(), &self.project);
        self.report(app, saved);
        self.load(app);
    }
}

/// Cửa sổ thử (VS_PROJECT) không bao giờ được mở dữ liệu thật: lỡ bấm "Đổi dự án" trong lúc đang thử
/// từng làm kịch bản chạy tiếp trên dự án thật.
fn outside_test(dir: &Path) -> Result<(), String> {
    if std::env::var_os("VS_PROJECT").is_some() && !dir.starts_with(std::env::temp_dir()) {
        return Err("Đây là cửa sổ THỬ nên chỉ mở được thư mục trong thư mục tạm.".into());
    }
    Ok(())
}

/// Chuẩn bị thư mục dự án. VS_NO_ENSURE (chỉ khi chạy trên dự án tạm) bỏ qua việc ghi file, để kịch bản
/// kiểm tra không đặt script giọng đọc thật vào dự án thử.
pub fn prepare(dir: &Path) -> Result<(), String> {
    outside_test(dir)?;
    if std::env::var_os("VS_PROJECT").is_some() && std::env::var_os("VS_NO_ENSURE").is_some() {
        for sub in ["library", "exports"] {
            std::fs::create_dir_all(dir.join(sub)).map_err(|x| x.to_string())?;
        }
        return if dir.join("CLAUDE.md").is_file() { Ok(()) } else { Err("Dự án này chưa có CLAUDE.md (quy tắc dựng video).".into()) };
    }
    project::ensure(dir)
}
