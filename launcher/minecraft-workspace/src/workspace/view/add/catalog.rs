use super::*;
use crate::workspace::{
    creation::{PackLogo, PackMenu},
    preferences::translate,
};
use gpui::{Animation, AnimationExt, relative};
use std::time::Duration;
mod filters;

impl Workspace {
    pub(super) fn pack_browser(&self, state: &Creation, compact: bool, cx: &Context<Self>) -> Div {
        let modrinth = state.source == "modrinth";
        let heading = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_none()
            .h(px(30.))
            .child(
                crate::workspace::editor::section_title("Modpacks")
                    .accessibility_id("pack-heading"),
            );
        let bar = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(div().min_w_0().flex_1().child(state.search.clone()))
            .when(!pack_sorts(state.source).is_empty(), |row| {
                row.child(self.pack_sort_control(state, compact, cx))
            })
            .when(!compact, |row| row.child(self.pack_view_switch(state, cx)))
            .when(compact && modrinth, |row| {
                row.child(
                    control("pack-filter-options", "Filters", !self.busy)
                        .on_workspace_action(cx, |this, _, cx| {
                            if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                                creation.pack_filters_open = !creation.pack_filters_open;
                                creation.pack_menu = None;
                                cx.notify();
                            }
                        })
                        .aria_expanded(state.pack_filters_open),
                )
            });
        let status = state.message.as_deref().filter(|message| {
            !state.fetching
                && (self.creation_window.is_none() || *message == "No matching modpacks.")
        });
        let retry = !state.fetching
            && state
                .message
                .as_deref()
                .is_some_and(|message| message != "No matching modpacks.");
        let feedback = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .flex_1()
            .when(state.fetching, |body| {
                let fill = div().h_full().rounded_full().bg(color("window.accent"));
                let fill = if cx.reduce_motion() {
                    fill.w_full().into_any_element()
                } else {
                    fill.w(relative(0.25))
                        .with_animation(
                            "pack-loading-pulse",
                            Animation::new(Duration::from_millis(1400)).repeat(),
                            |fill, t| {
                                let position = 1. - (2. * t - 1.).abs();
                                fill.relative().left(relative(position * 0.75))
                            },
                        )
                        .into_any_element()
                };
                body.child(
                    div()
                        .id("pack-loading")
                        .accessibility_id("pack-loading")
                        .role(Role::ProgressIndicator)
                        .aria_label(translate("Loading modpacks"))
                        .w(px(42.))
                        .h(px(3.))
                        .rounded_full()
                        .bg(color("controls.divider"))
                        .child(fill),
                )
            })
            .when_some(status, |body, message| {
                body.child(
                    div()
                        .id("pack-status")
                        .accessibility_id("pack-status")
                        .role(Role::Status)
                        .aria_label(message.to_owned())
                        .min_w_0()
                        .truncate()
                        .text_color(color("window.mutedText"))
                        .child(message.to_owned()),
                )
            })
            .when(retry, |body| {
                body.child(
                    control("pack-retry", "Retry", !self.busy).on_workspace_action(
                        cx,
                        |this, _, cx| {
                            if let Some(Dialog::Add { creation, .. }) = this.creation_dialog()
                                && creation.next.is_some()
                                && !creation.projects.is_empty()
                            {
                                this.load_more_packs(creation.generation, cx);
                            } else {
                                this.search_packs(cx);
                            }
                        },
                    ),
                )
            });
        let heading = if compact {
            (state.fetching || status.is_some() || retry).then_some(feedback)
        } else {
            Some(heading.child(feedback))
        };
        let panel = div()
            .flex()
            .gap_3()
            .min_w_0()
            .when(compact, |d| d.flex_col())
            .when(!compact, |d| d.flex_1().min_h_0())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .children(self.pack_results(state, compact, cx)),
            )
            .when(modrinth && (!compact || state.pack_filters_open), |d| {
                d.child(self.pack_filter_panel(state, compact, cx))
            });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .when(!compact, |d| d.flex_1().min_h_0())
            .children(heading)
            .child(bar.flex_none())
            .child(panel)
    }

    fn pack_sort_control(&self, state: &Creation, compact: bool, cx: &Context<Self>) -> Div {
        let sorts = pack_sorts(state.source);
        let value = sorts
            .iter()
            .find(|(key, _)| *key == state.pack_sort)
            .map_or("", |(_, label)| *label);
        let label = if compact {
            translate(value)
        } else {
            format!("{} {}", translate("Sort by"), translate(value)).into()
        };
        let menu = (state.pack_menu == Some(PackMenu::Sort)).then(|| {
            div().child(
                div()
                    .id("pack-sort-options")
                    .accessibility_id("pack-sort-options")
                    .role(Role::RadioGroup)
                    .aria_label(translate("Sort modpacks by"))
                    .flex()
                    .flex_col()
                    .children(sorts.iter().map(|&(key, title)| {
                        let row = menu_choice(
                            format!("pack-sort/{key}"),
                            translate(title),
                            key == state.pack_sort,
                        );
                        workspace_button_action(row, cx, move |this, _, cx| {
                            if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                                creation.pack_menu = None;
                                if creation.pack_sort != key {
                                    creation.pack_sort = key;
                                    this.search_packs(cx);
                                }
                                cx.notify();
                            }
                        })
                    })),
            )
        });
        self.pack_dropdown(PackMenu::Sort, label, menu, cx)
            .w(px(if compact { 120. } else { 172. }))
            .flex_none()
    }

    fn pack_dropdown(
        &self,
        kind: PackMenu,
        value: SharedString,
        menu: Option<Div>,
        cx: &Context<Self>,
    ) -> Div {
        let (id, title, width) = match kind {
            PackMenu::Sort => ("pack-sort", "Sort modpacks by", 184.),
            PackMenu::Versions => ("pack-game-version", "Minecraft versions", 200.),
        };
        let button = dropdown_trigger(id, translate(title), value, menu.is_some());
        let button = if self.busy {
            disabled_control(button.opacity(crate::workspace::theme::DISABLED_OPACITY))
        } else {
            workspace_button_action(button, cx, move |this, _, cx| {
                if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                    creation.pack_menu = (creation.pack_menu != Some(kind)).then_some(kind);
                    cx.notify();
                }
            })
        };
        dropdown_menu(button, menu, width, cx, |this, cx| {
            if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                creation.pack_menu = None;
                cx.notify();
            }
        })
    }

    pub(super) fn pack_details(
        &self,
        state: &Creation,
        project: &Project,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let heading = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                control("back-to-projects", "Back", !self.busy)
                    .on_workspace_action(cx, |this, _, cx| this.choose_project(None, cx))
                    .aria_description(translate("Back to modpack results")),
            )
            .child(pack_artwork(
                "pack-detail-artwork".into(),
                state.pack_logo(project, cx),
                if compact { 30. } else { 64. },
            ))
            .child(
                section_title(project.name.clone())
                    .text_size(px(15.))
                    .flex_1()
                    .min_w_0()
                    .id("pack-project-name")
                    .accessibility_id("pack-project-name")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(project.name.clone()),
            );
        let mut details = if compact {
            div().flex().flex_col().gap_1()
        } else {
            card()
        };
        let links = [
            ("project", "Project"),
            ("wiki", "Wiki"),
            ("source", "Source"),
            ("issues", "Issues"),
            ("discord", "Discord"),
        ];
        let actions = links
            .into_iter()
            .filter_map(|(key, label)| {
                let url = url::Url::parse(project.links.get(key)?).ok()?;
                if url.scheme() != "https"
                    || url.host().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return None;
                }
                let id = format!("pack-link/{key}");
                let link = pick(id.clone(), translate(label), false, None)
                    .accessibility_id(id)
                    .role(Role::Link)
                    .aria_description(url.to_string())
                    .text_color(color("window.accent"));
                Some(if self.busy {
                    disabled_control(link)
                } else {
                    workspace_button_action(link, cx, move |_, _, cx| cx.open_url(url.as_str()))
                })
            })
            .collect::<Vec<_>>();
        if !actions.is_empty() {
            details = details.child(div().flex().flex_wrap().gap_1().children(actions));
        }
        if !project.description.is_empty() {
            let height = if compact {
                68.
            } else {
                (self.creation_size()[1] * 0.36).clamp(180., 420.)
            };
            let text = pack_description(project, &state.description_scroll, height, self.busy);
            details = details.child(
                with_scrollbar("pack-details-scroll", &state.description_scroll, text).flex_none(),
            );
        } else if !state.fetching {
            details = details.child(
                div()
                    .text_color(color("window.mutedText"))
                    .child(translate("No description available.")),
            );
        }
        div().flex().flex_col().gap_2().child(heading).when(
            !state.fetching || !project.description.is_empty() || !project.links.is_empty(),
            |panel| panel.child(details),
        )
    }

    fn pack_view_switch(&self, state: &Creation, cx: &Context<Self>) -> Stateful<Div> {
        let columns = self.pack_columns(state);
        div()
            .id("pack-view")
            .accessibility_id("pack-view")
            .role(Role::RadioGroup)
            .aria_label(translate("Modpack view"))
            .flex()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(color("window.control"))
            .text_size(px(12.))
            .children([("card", "Card", false), ("list", "List", true)].map(
                |(key, label, list)| {
                    let checked = list == state.pack_list_view;
                    let option = radio(format!("pack-view/{key}"), translate(label), checked, None)
                        .w(px(65.))
                        .justify_center()
                        .border_color(gpui::transparent_black());
                    if self.busy {
                        return disabled_control(
                            option.opacity(crate::workspace::theme::DISABLED_OPACITY),
                        );
                    }
                    workspace_button_action(option, cx, move |this, _, cx| {
                        if !this.busy
                            && let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut()
                            && creation.pack_list_view != list
                        {
                            creation.pack_list_view = list;
                            let scroll = &creation.results_scroll;
                            let offset = -scroll.0.borrow().base_handle.offset().y;
                            let row = if list {
                                (offset / px(CARD_HEIGHT)) as usize * columns
                            } else {
                                (offset / px(LIST_HEIGHT)) as usize / columns
                            };
                            scroll.scroll_to_item(row, gpui::ScrollStrategy::Top);
                            cx.notify();
                        }
                    })
                },
            ))
    }

    fn pack_columns(&self, state: &Creation) -> usize {
        let side = if state.source == "modrinth" {
            FILTER_WIDTH + 12.
        } else {
            0.
        };
        ((self.creation_size()[0] - 256. - side) / 174.).clamp(2., 6.) as usize
    }

    fn pack_results(&self, state: &Creation, compact: bool, cx: &Context<Self>) -> Option<Div> {
        if state.projects.is_empty() {
            return None;
        }
        let cards = !compact && !state.pack_list_view;
        let columns = if cards { self.pack_columns(state) } else { 1 };
        let count = state.projects.len().div_ceil(columns);
        let row_height = if cards {
            CARD_HEIGHT
        } else if compact {
            56.
        } else {
            LIST_HEIGHT
        };
        let generation = state.generation;
        let height = row_height * count as f32;
        let rows = gpui::uniform_list(
            "pack-result-rows",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                if (range.start != 0 || range.end != 1 || count == 1)
                    && let Some(Dialog::Add { creation, .. }) = this.creation_dialog()
                {
                    this.show_pack_artwork(
                        range.start * columns..(range.end * columns).min(creation.projects.len()),
                        cx,
                    );
                }
                if range.end == count
                    && let Some(Dialog::Add { creation, .. }) = this.creation_dialog()
                    && creation.next.is_some()
                    && !creation.fetching
                    && creation.message.is_none()
                    && !this.busy
                {
                    let view = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |this, cx| this.load_more_packs(generation, cx));
                    });
                }
                let Some(Dialog::Add { creation, .. }) = this.creation_dialog() else {
                    return Vec::new();
                };
                range
                    .map(|row| {
                        let start = row * columns;
                        div()
                            .h(px(row_height))
                            .w_full()
                            .min_w_0()
                            .grid()
                            .grid_cols(columns as u16)
                            .gap(px(10.))
                            .pb(px(if cards { 10. } else { 4. }))
                            .children(
                                (start..(start + columns).min(creation.projects.len()))
                                    .map(|index| this.pack_tile(creation, index, compact, cx)),
                            )
                    })
                    .collect()
            }),
        )
        .track_scroll(&state.results_scroll)
        .flex_1()
        .min_h_0()
        .w_full()
        .pr_3();
        let scroll = &state.results_scroll.0.borrow().base_handle;
        let content = div()
            .id("pack-results")
            .accessibility_id("pack-results")
            .role(Role::ScrollView)
            .aria_label(translate("Modpack results"))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(rows);
        Some(
            with_scrollbar(
                "pack-scroll",
                scroll,
                scroll_control(content, scroll, self.busy),
            )
            .max_h(px(height))
            .when(compact, |d| d.flex_none().h(px(height.min(172.)))),
        )
    }

    fn pack_tile(
        &self,
        state: &Creation,
        index: usize,
        compact: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let cards = !compact && !state.pack_list_view;
        let project = &state.projects[index];
        let selected = state.last_project == Some(index);
        let artwork = pack_artwork(
            format!("pack-artwork/{index}"),
            state.pack_logo(project, cx),
            if cards {
                104.
            } else if compact {
                32.
            } else {
                48.
            },
        );
        let tile = div()
            .id(("pack", index))
            .accessibility_id(format!("pack-result/{index}"))
            .role(Role::Button)
            .aria_label(project.name.clone())
            .aria_selected(selected)
            .flex()
            .flex_none()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(10.))
            .border_1()
            .border_color(color("controls.divider"))
            .bg(color(if selected {
                "window.selection"
            } else {
                "controls.card"
            }))
            .when(cards, |tile| tile.flex_col())
            .when(!cards, |tile| tile.items_center().px_2().gap_2())
            .child(if cards {
                div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .py_2()
                    .rounded_t(px(9.))
                    .bg(color("window.surface"))
                    .child(artwork)
            } else {
                div().flex_none().child(artwork)
            })
            .child(
                div()
                    .min_w_0()
                    .py_2()
                    .when(cards, |copy| copy.px_2())
                    .when(!cards, |copy| copy.flex_1())
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(project.name.clone()),
                    )
                    .when(cards || !project.description.is_empty(), |copy| {
                        copy.child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(color("window.mutedText"))
                                .when(cards, |text| text.mt_1().h(px(32.)))
                                .when(!compact, |text| text.line_clamp(2).overflow_hidden())
                                .when(compact, |text| text.truncate())
                                .child(
                                    project
                                        .description
                                        .split_whitespace()
                                        .collect::<Vec<_>>()
                                        .join(" "),
                                ),
                        )
                    }),
            )
            .when(cards, |tile| {
                tile.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .pb_2()
                        .text_size(px(11.))
                        .text_color(color("window.mutedText"))
                        .child(
                            self.creation_source_artwork(state.source)
                                .size(px(13.))
                                .flex_none(),
                        )
                        .child(provider_name(state.source))
                        .child(
                            glyph("chevron-right", color("window.mutedText").into())
                                .ml_auto()
                                .size(px(12.)),
                        ),
                )
            })
            .when(!cards, |tile| {
                tile.child(
                    glyph("chevron-right", color("window.mutedText").into())
                        .size(px(14.))
                        .flex_none(),
                )
            });
        if self.busy {
            return disabled_control(tile.opacity(crate::workspace::theme::DISABLED_OPACITY));
        }
        workspace_button_action(
            tile.hover(|s| s.bg(color("window.hover"))),
            cx,
            move |this, _, cx| {
                if let Some(Dialog::Add { creation, .. }) = this.creation_dialog()
                    && creation.project.is_none()
                    && let Some(project) = creation.projects.get(index)
                {
                    this.choose_project(Some(project.clone()), cx);
                }
            },
        )
    }
}

const FILTER_WIDTH: f32 = 206.;
const CARD_HEIGHT: f32 = 230.;
const LIST_HEIGHT: f32 = 74.;

pub(super) fn provider_name(source: &str) -> &'static str {
    SOURCES
        .iter()
        .find(|(id, _)| *id == source)
        .map_or("Modpacks", |(_, name)| name)
}

fn pack_description(
    project: &Project,
    scroll: &ScrollHandle,
    height: f32,
    busy: bool,
) -> Stateful<Div> {
    let text = div()
        .id("pack-description-scroll")
        .accessibility_id("pack-description-scroll")
        .role(Role::ScrollView)
        .aria_label(translate("Description"))
        .max_h(px(height))
        .pr_3()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .child(
            div()
                .id("pack-description")
                .accessibility_id("pack-description")
                .role(Role::Label)
                .aria_label(project.description.clone())
                .line_height(px(19.))
                .child(project.description.clone()),
        );
    scroll_control(text, scroll, busy)
}

fn scroll_control(text: Stateful<Div>, scroll: &ScrollHandle, busy: bool) -> Stateful<Div> {
    if busy {
        return disabled_control(text);
    }
    let scroll = scroll.clone();
    let viewport = scroll.clone();
    let move_text = move |delta: Pixels, window: &mut Window| {
        let y = scroll.offset().y - delta;
        scroll.set_offset(point(px(0.), y.clamp(-scroll.max_offset().y, px(0.))));
        window.refresh();
    };
    let page = {
        let scroll = viewport;
        let move_text = move_text.clone();
        move |direction: f32, window: &mut Window| {
            move_text(scroll.bounds().size.height * (direction * 0.85), window);
        }
    };
    let up = page.clone();
    let down = page.clone();
    text.focusable()
        .tab_stop(true)
        .rounded(px(4.))
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|s| s.border_color(color("window.accent")))
        .on_a11y_action(AccessibleAction::ScrollUp, move |_, window, _| {
            up(-1., window)
        })
        .on_a11y_action(AccessibleAction::ScrollDown, move |_, window, _| {
            down(1., window)
        })
        .on_key_down(move |event, window, cx| {
            match event.keystroke.key.as_str() {
                "up" => move_text(px(-38.), window),
                "down" => move_text(px(38.), window),
                "pageup" => page(-1., window),
                "pagedown" => page(1., window),
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
        })
}

fn pack_artwork(id: String, logo: PackLogo, size: f32) -> Stateful<Div> {
    let label = match &logo {
        PackLogo::Loading => "Loading modpack artwork",
        PackLogo::Ready(_) => "Modpack artwork",
        PackLogo::Unavailable => "Modpack artwork unavailable",
    };
    let frame = div()
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::Image)
        .aria_label(translate(label))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size));
    match logo {
        PackLogo::Ready(image) => frame.child(crate::icons::pack_thumbnail(image).size_full()),
        _ => frame.rounded(px(6.)).bg(color("controls.iconTile")).child(
            glyph("mods", color("window.mutedText").into())
                .size(px(size * 0.48))
                .opacity(0.6),
        ),
    }
}
