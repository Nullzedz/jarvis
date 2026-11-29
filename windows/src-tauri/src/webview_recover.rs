// The island's WebView2 losing one of its processes (#124).
//
// The island once went blank while JARVIS kept running: its window still sized itself
// (asleep, awake) but nothing was painted, over any app, until a restart. WebView2 reports
// such failures through ProcessFailed; nothing listened, so nothing was logged or recovered.
// Now each failure is logged, and the island brings itself back: a dead or hung page is
// reloaded; a lost GPU process gets the webview hidden and shown again, which makes it
// attach a new surface.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::ProcessFailedEventHandler;
use wv2_core::Interface;

use crate::island;

pub fn install(app: &tauri::AppHandle) {
    let Some(win) = island::window(app) else { return };
    let result = win.with_webview(|webview| unsafe {
        let controller = webview.controller();
        let core = match controller.CoreWebView2() {
            Ok(core) => core,
            Err(err) => {
                crate::log::line(format!("island webview: no webview: {err}"));
                return;
            }
        };
        let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0i32);
            if let Ok(args) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                let _ = args.Reason(&mut reason);
                let _ = args.ExitCode(&mut code);
            }
            let action = action(kind);
            crate::log::line(format!(
                "island webview: {} ({}, exit code {code}), {}",
                kind_name(kind),
                reason_name(reason),
                match action {
                    Action::Reload => "reloading the island",
                    Action::Reshow => "showing the island again",
                    Action::None => "nothing to do",
                }
            ));
            match action {
                Action::Reload => {
                    if let Some(core) = sender {
                        core.Reload()?;
                    }
                }
                Action::Reshow => {
                    controller.SetIsVisible(false)?;
                    controller.SetIsVisible(true)?;
                    controller.NotifyParentWindowPositionChanged()?;
                }
                Action::None => {}
            }
            Ok(())
        }));
        let mut token = 0i64;
        if let Err(err) = core.add_ProcessFailed(&handler, &mut token) {
            crate::log::line(format!("island webview: cannot listen: {err}"));
        }
    });
    if let Err(err) = result {
        crate::log::line(format!("island webview: {err}"));
    }
}

#[derive(Debug, PartialEq)]
enum Action {
    Reload,
    Reshow,
    None,
}

fn action(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Action {
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
        | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
        | COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => Action::Reload,
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => Action::Reshow,
        // The browser process gone takes the whole webview with it; only a restart helps.
        _ => Action::None,
    }
}

fn kind_name(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> &'static str {
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "browser process exited",
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "page process exited",
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "page process hung",
        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => "frame process exited",
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "GPU process exited",
        _ => "helper process exited",
    }
}

fn reason_name(reason: COREWEBVIEW2_PROCESS_FAILED_REASON) -> &'static str {
    match reason {
        COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED => "crashed",
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE => "unresponsive",
        COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED => "terminated",
        COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY => "out of memory",
        COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED => "failed to launch",
        COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED => "profile deleted",
        _ => "unexpected",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_has_its_recovery() {
        assert_eq!(action(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED), Action::Reload);
        assert_eq!(action(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE), Action::Reload);
        assert_eq!(action(COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED), Action::Reshow);
        assert_eq!(action(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED), Action::None);
        assert_eq!(action(COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED), Action::None);
    }
}
