#![allow(unexpected_cfgs)]


pub mod links;

use std::sync::Mutex;

const DISABLE_ENV: &str = "HELM_ADE_DISABLE_NOTIFICATIONS";

pub const AGENT_UPDATES_TARGET: &str = "__zeron_agent_updates__";

pub const LINK_PREFIX: &str = "helm-ade://notification/";

pub fn link(target: &str) -> String {
    format!("{LINK_PREFIX}{target}")
}

pub fn link_target(url: &str) -> Option<&str> {
    url.strip_prefix(LINK_PREFIX)
        .filter(|target| !target.is_empty())
}

type ClickHandler = Box<dyn Fn(String) + Send>;

static CLICK: Mutex<Option<ClickHandler>> = Mutex::new(None);

pub fn post(title: &str, body: &str, target: Option<&str>) {
    if std::env::var_os(DISABLE_ENV).is_some() {
        return;
    }
    post_impl(title, body, target);
}

pub fn on_click(handler: impl Fn(String) + Send + 'static) {
    *CLICK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Box::new(handler));
    #[cfg(target_os = "macos")]
    on_main(|| unsafe { macos::install_delegate() });
}

#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
fn clicked(target: String) {
    if let Some(handler) = CLICK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
    {
        handler(target);
    }
}

pub fn set_app_bundle_id(id: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = macos::APP_BUNDLE_ID.set(id.replace('\0', ""));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = id;
}

pub fn bundle_id_of(app: &std::path::Path) -> Option<String> {
    let plist = std::fs::read_to_string(app.join("Contents").join("Info.plist")).ok()?;
    let key = plist.find("<key>CFBundleIdentifier</key>")?;
    let rest = &plist[key..];
    let start = rest.find("<string>")? + "<string>".len();
    let end = rest[start..].find("</string>")?;
    Some(rest[start..start + end].trim().to_owned()).filter(|id| !id.is_empty())
}

#[cfg(target_os = "macos")]
fn on_main(work: impl FnOnce() + Send + 'static) {
    use std::ffi::c_void;
    unsafe extern "C" {
        static _dispatch_main_q: c_void;
        fn dispatch_async_f(
            queue: *const c_void,
            context: *mut c_void,
            work: extern "C" fn(*mut c_void),
        );
        fn pthread_main_np() -> i32;
    }
    extern "C" fn trampoline(context: *mut c_void) {
        let work = unsafe { Box::from_raw(context as *mut Box<dyn FnOnce() + Send>) };
        work();
    }
    if unsafe { pthread_main_np() } != 0 {
        work();
        return;
    }
    let boxed: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(work));
    unsafe {
        dispatch_async_f(
            &raw const _dispatch_main_q,
            Box::into_raw(boxed) as *mut c_void,
            trampoline,
        );
    }
}

#[cfg(target_os = "macos")]
fn post_impl(title: &str, body: &str, target: Option<&str>) {
    let (title, body, target) = (title.to_owned(), body.to_owned(), target.map(str::to_owned));
    on_main(move || {
        if unsafe { macos::post_user_notification(&title, &body, target.as_deref()) } {
            return;
        }
        tracing::warn!("no notification center for this process; posting through osascript");
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            applescript_escape(&body),
            applescript_escape(&title),
        );
        std::thread::spawn(move || {
            let result = std::process::Command::new("osascript")
                .args(["-e", &script])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            match result {
                Ok(status) if status.success() => {}
                Ok(status) => tracing::debug!(?status, "osascript notification failed"),
                Err(err) => tracing::debug!(error = %err, "osascript unavailable"),
            }
        });
    });
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, CString, c_char};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use objc::declare::ClassDecl;
    use objc::runtime::{BOOL, Class, Imp, Method, Object, Sel, YES};
    use objc::{class, msg_send, sel, sel_impl};

    pub(super) fn load_foundation() -> bool {
        static LOADED: OnceLock<bool> = OnceLock::new();
        *LOADED.get_or_init(|| {
            unsafe extern "C" {
                fn dlopen(path: *const c_char, mode: i32) -> *mut std::ffi::c_void;
            }
            const RTLD_LAZY: i32 = 0x1;
            const RTLD_GLOBAL: i32 = 0x8;
            let path = c"/System/Library/Frameworks/Foundation.framework/Foundation";
            !unsafe { dlopen(path.as_ptr(), RTLD_LAZY | RTLD_GLOBAL) }.is_null()
        })
    }

    const DEFAULT_BUNDLE_ID: &str = "io.github.valthvn.helm-ade";

    pub(super) static APP_BUNDLE_ID: OnceLock<String> = OnceLock::new();

    const TARGET_KEY: &CStr = c"chatId";

    fn app_bundle_id() -> CString {
        let id = APP_BUNDLE_ID
            .get()
            .map(String::as_str)
            .unwrap_or(DEFAULT_BUNDLE_ID);
        CString::new(id).unwrap_or_else(|_| CString::new(DEFAULT_BUNDLE_ID).unwrap())
    }

    unsafe fn ns_string(text: &CStr) -> *mut Object {
        unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
    }

    unsafe fn center() -> *mut Object {
        if !load_foundation() {
            return std::ptr::null_mut();
        }
        let Some(center_class) = Class::get("NSUserNotificationCenter") else {
            return std::ptr::null_mut();
        };
        unsafe {
            if APP_BUNDLE_ID.get().is_some() {
                identity::adopt();
            }
            let mut center: *mut Object = msg_send![center_class, defaultUserNotificationCenter];
            if center.is_null() && identity::adopt() {
                center = msg_send![center_class, defaultUserNotificationCenter];
            }
            center
        }
    }

    pub(super) unsafe fn install_delegate() {
        unsafe {
            let center = center();
            if !center.is_null() {
                let _: () = msg_send![center, setDelegate: delegate()];
            }
        }
    }

    pub(super) unsafe fn post_user_notification(
        title: &str,
        body: &str,
        target: Option<&str>,
    ) -> bool {
        let (Ok(title), Ok(body), Ok(target)) = (
            CString::new(title.replace('\0', "")),
            CString::new(body.replace('\0', "")),
            target.map(CString::new).transpose(),
        ) else {
            return false;
        };
        unsafe {
            let center = center();
            if center.is_null() {
                return false;
            }
            let _: () = msg_send![center, setDelegate: delegate()];
            let note: *mut Object = msg_send![class!(NSUserNotification), new];
            let _: () = msg_send![note, setTitle: ns_string(&title)];
            let _: () = msg_send![note, setInformativeText: ns_string(&body)];
            if let Some(target) = target {
                tag_target(note, &target);
            }
            let _: () = msg_send![center, deliverNotification: note];
            let _: () = msg_send![note, release];
        }
        true
    }

    pub(super) unsafe fn tag_target(note: *mut Object, target: &CStr) {
        unsafe {
            let info: *mut Object = msg_send![
                class!(NSDictionary),
                dictionaryWithObject: ns_string(target)
                forKey: ns_string(TARGET_KEY)
            ];
            let _: () = msg_send![note, setUserInfo: info];
        }
    }

    extern "C" fn should_present(
        _this: &Object,
        _sel: Sel,
        _center: *mut Object,
        _notification: *mut Object,
    ) -> BOOL {
        YES
    }

    extern "C" fn did_activate(
        _this: &Object,
        _sel: Sel,
        _center: *mut Object,
        notification: *mut Object,
    ) {
        let target = unsafe {
            let info: *mut Object = msg_send![notification, userInfo];
            if info.is_null() {
                return;
            }
            let value: *mut Object = msg_send![info, objectForKey: ns_string(TARGET_KEY)];
            if value.is_null() {
                return;
            }
            let utf8: *const c_char = msg_send![value, UTF8String];
            if utf8.is_null() {
                return;
            }
            CStr::from_ptr(utf8).to_string_lossy().into_owned()
        };
        super::clicked(target);
    }

    pub(super) fn delegate() -> *mut Object {
        static DELEGATE: OnceLock<usize> = OnceLock::new();
        *DELEGATE.get_or_init(|| unsafe {
            let mut decl = ClassDecl::new("ZeronNotifyDelegate", class!(NSObject))
                .expect("ZeronNotifyDelegate registered twice");
            decl.add_method(
                sel!(userNotificationCenter:shouldPresentNotification:),
                should_present as extern "C" fn(&Object, Sel, *mut Object, *mut Object) -> BOOL,
            );
            decl.add_method(
                sel!(userNotificationCenter:didActivateNotification:),
                did_activate as extern "C" fn(&Object, Sel, *mut Object, *mut Object),
            );
            let class = decl.register();
            let instance: *mut Object = msg_send![class, new];
            instance as usize
        }) as *mut Object
    }

    mod identity {
        use super::*;

        unsafe extern "C" {
            fn class_getInstanceMethod(cls: *const Class, name: Sel) -> *mut Method;
            fn method_getImplementation(method: *const Method) -> Imp;
            fn method_setImplementation(method: *mut Method, imp: Imp) -> Imp;
        }

        static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

        extern "C" fn bundle_identifier_override(this: &Object, sel: Sel) -> *mut Object {
            unsafe {
                let main: *mut Object = msg_send![class!(NSBundle), mainBundle];
                if std::ptr::eq(this, main) {
                    return ns_string(&app_bundle_id());
                }
                match ORIGINAL.load(Ordering::Relaxed) {
                    0 => std::ptr::null_mut(),
                    imp => {
                        let original: extern "C" fn(&Object, Sel) -> *mut Object =
                            std::mem::transmute(imp);
                        original(this, sel)
                    }
                }
            }
        }

        pub(super) fn adopt() -> bool {
            static ADOPTED: OnceLock<bool> = OnceLock::new();
            *ADOPTED.get_or_init(|| unsafe {
                match Class::get("NSWorkspace") {
                    Some(workspace_class) => {
                        let workspace: *mut Object = msg_send![workspace_class, sharedWorkspace];
                        let url: *mut Object = msg_send![
                            workspace,
                            URLForApplicationWithBundleIdentifier: ns_string(&app_bundle_id())
                        ];
                        if url.is_null() {
                            return false;
                        }
                    }
                    None if APP_BUNDLE_ID.get().is_some() => {}
                    None => return false,
                }
                let method = class_getInstanceMethod(class!(NSBundle), sel!(bundleIdentifier));
                if method.is_null() {
                    return false;
                }
                ORIGINAL.store(method_getImplementation(method) as usize, Ordering::Relaxed);
                let replacement: extern "C" fn(&Object, Sel) -> *mut Object =
                    bundle_identifier_override;
                method_setImplementation(method, std::mem::transmute::<_, Imp>(replacement));
                true
            })
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn applescript_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\n', '\r'], " ")
}

#[cfg(target_os = "linux")]
fn post_impl(title: &str, body: &str, target: Option<&str>) {
    let (title, body, target) = (title.to_owned(), body.to_owned(), target.map(str::to_owned));
    std::thread::spawn(move || {
        let send = || {
            let mut command = std::process::Command::new("notify-send");
            command.arg("--app-name=Helm");
            command
        };
        if let Some(target) = target {
            // Runs until the notification is clicked or gone, and says which.
            let mut command = send();
            command.args(["--action=default=Open", "--", &title, &body]);
            match linux::answer(command, target) {
                linux::Answer::Clicked(target) => return clicked(target),
                linux::Answer::Gone => return,
                linux::Answer::Refused => {}
            }
        }
        let mut command = send();
        command
            .args(["--", &title, &body])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        match command.status() {
            Ok(status) if status.success() => {}
            Ok(status) => tracing::debug!(?status, "notify-send failed"),
            Err(err) => tracing::debug!(error = %err, "notify-send unavailable"),
        }
    });
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::Read as _;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, PoisonError};

    /// Notifications waiting for a click, by what they are about, oldest first. Some desktops keep them for days.
    static WAITING: Mutex<Vec<(String, Child)>> = Mutex::new(Vec::new());
    const KEPT: usize = 8;

    #[derive(Debug, PartialEq)]
    pub(super) enum Answer {
        Clicked(String),
        Gone,
        /// Too old to know actions, or no server to show it: nothing was shown.
        Refused,
    }

    pub(super) fn answer(mut command: Command, target: String) -> Answer {
        let spawned = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = spawned else {
            return Answer::Refused;
        };
        let (Some(mut out), id) = (child.stdout.take(), child.id()) else {
            return Answer::Refused;
        };
        let waiting = || WAITING.lock().unwrap_or_else(PoisonError::into_inner);
        let over: Vec<Child> = {
            let mut waiting = waiting();
            // The newest about a task takes the place of the last.
            let mut over: Vec<_> = waiting.extract_if(.., |(about, _)| *about == target).collect();
            waiting.push((target.clone(), child));
            let more = waiting.len().saturating_sub(KEPT);
            over.extend(waiting.drain(..more));
            over.into_iter().map(|(_, child)| child).collect()
        };
        for mut child in over {
            let _ = child.kill();
            let _ = child.wait();
        }
        let mut said = String::new();
        let _ = out.read_to_string(&mut said);
        let mine = {
            let mut waiting = waiting();
            let at = waiting.iter().position(|(_, child)| child.id() == id);
            at.map(|at| waiting.remove(at).1)
        };
        let ended = mine.map(|mut child| child.wait());
        match ended {
            _ if said.trim() == "default" => Answer::Clicked(target),
            Some(Ok(status)) if !status.success() => Answer::Refused,
            _ => Answer::Gone,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn run(script: &str, target: &str) -> Answer {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            answer(command, target.into())
        }

        #[test]
        fn a_click_is_told_and_a_newer_one_takes_the_place_of_the_last() {
            assert_eq!(run("echo default", "a"), Answer::Clicked("a".into()));
            assert_eq!(run("true", "a"), Answer::Gone);
            assert_eq!(run("echo 'Unknown option'; exit 1", "a"), Answer::Refused);
            let old = std::thread::spawn(|| run("exec sleep 60", "b"));
            while !WAITING.lock().unwrap().iter().any(|(about, _)| about == "b") {
                std::thread::yield_now();
            }
            assert_eq!(run("echo default", "b"), Answer::Clicked("b".into()));
            assert_eq!(old.join().unwrap(), Answer::Gone);
        }
    }
}

/// The click opens the app by its `helm-ade://` link, which the installer registers.
#[cfg(any(windows, test))]
fn toast_xml(title: &str, body: &str, target: Option<&str>) -> String {
    // XML allows no control characters, not even escaped.
    let escape = |text: &str| {
        text.chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect::<String>()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let launch = target
        .map(|target| format!(r#" activationType="protocol" launch="{}""#, escape(&link(target))))
        .unwrap_or_default();
    format!(
        r#"<toast{launch}><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,
        escape(title),
        escape(body)
    )
}

#[cfg(windows)]
fn post_impl(title: &str, body: &str, target: Option<&str>) {
    let (xml, target) = (toast_xml(title, body, target), target.map(str::to_owned));
    std::thread::spawn(move || {
        if let Err(err) = toast::show(&xml, target.as_deref()) {
            tracing::debug!(error = %err, "couldn't show a notification");
        }
    });
}

#[cfg(windows)]
mod toast {
    use sha2::Digest as _;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows::core::{HSTRING, h};

    /// Registered by `dist/windows/helm-ade.iss`.
    const SENDER: &HSTRING = h!("io.github.valthvn.helm-ade");

    pub(super) fn show(xml: &str, target: Option<&str>) -> windows::core::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        if let Some(target) = target {
            // The newest about a task takes the place of the last. A tag holds 64 characters.
            toast.SetTag(&HSTRING::from(format!("{:x}", sha2::Sha256::digest(target))))?;
        }
        ToastNotificationManager::CreateToastNotifierWithId(SENDER)?.Show(&toast)
    }

    #[test]
    #[ignore = "needs Helm installed"]
    fn windows_takes_a_notification() {
        show(&super::toast_xml("Helm & co", "<done>\u{7}\nin \"api\"", Some("chat-1")), Some("chat-1")).unwrap();
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn post_impl(_title: &str, _body: &str, _target: Option<&str>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toast_escapes_its_text_and_opens_the_task_it_is_about() {
        assert_eq!(
            toast_xml("a & b", "<done>\u{7} \"now\"", Some("chat-1")),
            concat!(
                r#"<toast activationType="protocol" launch="helm-ade://notification/chat-1">"#,
                r#"<visual><binding template="ToastGeneric"><text>a &amp; b</text>"#,
                r#"<text>&lt;done&gt; &quot;now&quot;</text></binding></visual></toast>"#
            )
        );
        assert!(toast_xml("a", "b", None).starts_with("<toast><visual>"));
    }

    #[test]
    fn applescript_escaping() {
        assert_eq!(applescript_escape("plain"), "plain");
        assert_eq!(
            applescript_escape(r#"say "hi" \ bye"#),
            r#"say \"hi\" \\ bye"#
        );
        assert_eq!(applescript_escape("two\nlines\r\n"), "two lines  ");
    }

    #[test]
    fn links_round_trip_their_target() {
        assert_eq!(link("chat-1"), "helm-ade://notification/chat-1");
        assert_eq!(link_target(&link("chat-1")), Some("chat-1"));
        assert_eq!(link_target(LINK_PREFIX), None);
        assert_eq!(link_target("helm-ade://chat/x"), None);
    }

    #[test]
    fn reads_the_bundle_id_from_an_app_plist() {
        let dir = std::env::temp_dir().join(format!("zeron-notify-{}", std::process::id()));
        let contents = dir.join("Helm Dev.app").join("Contents");
        std::fs::create_dir_all(&contents).unwrap();
        std::fs::write(
            contents.join("Info.plist"),
            "<dict>\n<key>CFBundleName</key>\n<string>Helm Dev</string>\n\
             <key>CFBundleIdentifier</key>\n    <string>io.github.valthvn.helm-ade.dev</string>\n</dict>",
        )
        .unwrap();
        assert_eq!(
            bundle_id_of(&dir.join("Helm Dev.app")).as_deref(),
            Some("io.github.valthvn.helm-ade.dev")
        );
        assert_eq!(bundle_id_of(&dir.join("Missing.app")), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn clicked_banner_reports_its_target() {
        use objc::runtime::Object;
        use objc::{class, msg_send, sel, sel_impl};
        use std::sync::{Arc, Mutex};

        let clicked = Arc::new(Mutex::new(Vec::new()));
        let sink = clicked.clone();
        *CLICK.lock().unwrap() = Some(Box::new(move |target| sink.lock().unwrap().push(target)));
        assert!(macos::load_foundation());
        unsafe {
            let delegate = macos::delegate();
            let note: *mut Object = msg_send![class!(NSUserNotification), new];
            macos::tag_target(note, c"chat-42");
            let center: *mut Object = std::ptr::null_mut();
            let _: () =
                msg_send![delegate, userNotificationCenter: center didActivateNotification: note];
            let bare: *mut Object = msg_send![class!(NSUserNotification), new];
            let _: () =
                msg_send![delegate, userNotificationCenter: center didActivateNotification: bare];
            let _: () = msg_send![note, release];
            let _: () = msg_send![bare, release];
        }
        assert_eq!(*clicked.lock().unwrap(), vec!["chat-42".to_string()]);
    }
}
