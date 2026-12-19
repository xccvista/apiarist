//! 断点只改变本窗口的临时状态，用户折叠偏好仍由视图态管理。
use crate::shell;
use crate::ui::app::orch_labels::orch_open_task_count;
use crate::ui::*;

impl ApiaristView {
    pub(super) fn resize_navigation(&mut self, width: f32, cx: &mut Context<Self>) {
        let visibility_changed =
            shell::inspector_visible_at(self.viewport_w) != shell::inspector_visible_at(width);
        let nav_changed = shell::bottom_nav_at(self.viewport_w) != shell::bottom_nav_at(width);
        let list_changed =
            shell::auto_fold_sessions(self.viewport_w) != shell::auto_fold_sessions(width);
        self.viewport_w = width;
        if nav_changed {
            self.overlay.nav_more_open = false;
        }
        if list_changed {
            self.overlay.narrow_sessions_open = false;
        }
        if visibility_changed || nav_changed || list_changed {
            cx.notify();
        }
    }

    pub(super) fn render_navigation(&self, view: &Entity<Self>, compact: bool) -> AnyElement {
        let badges = shell::RailBadges {
            needs_input: self.needs_input_count(),
            inbox_pending: self.inbox_pending as usize,
            orch_running: orch_open_task_count(&self.orch_tasks),
        };
        let target = view.clone();
        let select = move |next, _: &mut Window, cx: &mut App| {
            target.update(cx, |this, cx| this.set_view(next, cx));
        };
        if compact {
            let target = view.clone();
            shell::bottom_rail(
                self.view,
                badges,
                self.overlay.nav_more_open,
                select,
                move |cx| {
                    target.update(cx, |this, cx| {
                        this.overlay.nav_more_open = !this.overlay.nav_more_open;
                        cx.notify();
                    });
                },
            )
        } else {
            shell::rail(self.view, self.connected, badges, select)
        }
    }
}
