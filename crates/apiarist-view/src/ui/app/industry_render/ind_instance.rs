use crate::ui::*;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::Disableable;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::app::dir_dialog::DirPick;

impl ApiaristView {
    pub(super) fn render_ind_instance_form(
        &self,
        view: &Entity<Self>,
        pack_for_new: String,
        bound: bool,
    ) -> AnyElement {
        let view = view.clone();
        let create_view = view.clone();
        let new_project_form = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .child("新建项目实例"),
            )
            .child(Input::new(&self.ind_project_name).w_full())
            .child(self.dir_input_row(&view, DirPick::ProjectRoot))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("ind-project-create")
                            .debug_selector(|| "ind-project-create".to_string())
                            .label("新建项目实例")
                            .disabled(pack_for_new.is_empty())
                            .on_click(move |_, _, cx| {
                                let pack = pack_for_new.clone();
                                AppContext::update_entity(cx, &create_view, |this, cx| {
                                    this.create_project_instance(pack.clone(), cx);
                                });
                            }),
                    )
                    .child(div().text_xs().text_color(rgb(MUTED)).child(if bound {
                        "绑定当前行业包"
                    } else {
                        "当前项目未绑定行业包，先绑定后再新建"
                    })),
            );
        new_project_form.into_any()
    }

    pub(super) fn render_ind_instance(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let active_pack = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .and_then(|p| p.industry.clone());
        let pack_for_new = active_pack.clone().unwrap_or_default();
        let new_project_form =
            self.render_ind_instance_form(&view, pack_for_new.clone(), active_pack.is_some());
        let mut cards: Vec<AnyElement> = Vec::new();
        cards.push(
            div()
                .id("ind-new-project-form")
                .debug_selector(|| "ind-new-project-form".to_string())
                .child(new_project_form)
                .into_any(),
        );
        cards.push(self.render_ind_preview(&view));
        for p in &self.projects {
            self.push_ind_project_card(&view, &mut cards, p);
        }
        div()
                .id("ind-instance")
                                   .debug_selector(|| "ind-instance".to_string())
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .gap_2()
                .overflow_y_scroll()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(
                            "行业包是契约，项目是它在某个目录下的实例；会话 / 资产 / 知识投影 / 编排都属于项目。",
                        )),
                )
                .children(cards)
                .into_any()
    }
}
