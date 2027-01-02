use super::*;
use crate::workspace::view::loading::loading_indicator;
use crate::workspace::{
    creation::{PackLogo, PackMenu},
    preferences::{shell, translate},
};
mod filters;

impl Workspace {
    pub(super) fn pack_browser(&self, state: &Creation, compact: bool, cx: &Context<Self>) -> Div {
        let modrinth = state.source == "modrinth";
        let bar = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(shell::search_field(state.search.clone()).flex_1().min_w_0())
            .when(!pack_sorts(state.source).is_empty(), |row| {
                row.child(self.pack_sort_control(state, compact, cx))
            })
            .when(!compact, |row| {
                row.child(self.pack_view_dropdown(state, cx))
            })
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
        let status = state.message.as_deref().filter(|_| !state.fetching);
        let retry = status.is_some_and(|message| message != "No matching modpacks.");
        let feedback = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .min_w_0()
            .max_w_full()
            .when(!state.projects.is_empty() && retry, |body| {
                body.bg(color("controls.card"))
                    .rounded(px(10.))
                    .px_3()
                    .py_2()
            })
            .when(state.fetching, |body| {
                body.child(loading_indicator(
                    "pack-loading",
                    translate("Loading modpacks"),
                    px(if compact || !state.projects.is_empty() {
                        44.
                    } else {
                        80.
                    }),
                    cx,
                ))
            })
            .when_some(status, |body, message| {
                body.child(
                    div()
                        .id("pack-status")
                        .accessibility_id("pack-status")
                        .role(Role::Status)
                        .aria_label(message.to_owned())
                        .min_w_0()
                        .text_center()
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
        let results = if !compact && state.pack_list_view {
            table::card()
        } else {
            div()
        }
        .relative()
        .flex()
        .flex_col()
        .min_w_0()
        .min_h_0()
        .flex_1()
        .when(compact, |body| body.flex_none())
        .when(compact && state.projects.is_empty(), |body| {
            body.h(px(172.))
        })
        .children(self.pack_results(state, compact, cx))
        .when(state.fetching || status.is_some(), |body| {
            body.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(feedback),
            )
        });
        let catalog = div()
            .flex()
            .flex_col()
            .gap_2()
            .min_w_0()
            .when(!compact, |d| d.flex_1().min_h_0())
            .child(bar.flex_none())
            .child(results);
        div()
            .flex()
            .gap_3()
            .min_w_0()
            .when(compact, |d| d.flex_col())
            .when(!compact, |d| d.flex_1().min_h_0())
            .child(catalog)
            .when(modrinth && (!compact || state.pack_filters_open), |d| {
                d.child(self.pack_filter_panel(state, compact, cx))
            })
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
            PackMenu::View => ("pack-view", "Modpack view", 104.),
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
        let heading = shell::card()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .py_2()
            .when(compact, |row| {
                row.child(
                    control("pack-results-button", "Modpack results", !self.busy)
                        .on_workspace_action(cx, |this, _, cx| this.choose_project(None, cx)),
                )
            })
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
            )
            .when(project.archived, |row| {
                row.child(
                    div()
                        .id("pack-archived")
                        .accessibility_id("pack-archived")
                        .role(Role::Status)
                        .aria_label(translate("This project has been archived."))
                        .text_color(color("window.warning"))
                        .child(translate("This project has been archived.")),
                )
            });
        let provider = match state.source {
            "modrinth" => "Open Modrinth",
            "technic" => "Open Technic",
            _ => "Open Project",
        };
        let links = [
            ("project", "pack-link/project", "Provider", provider),
            ("wiki", "pack-link/wiki", "Wiki", "Open Wiki"),
            ("source", "pack-link/source", "Source", "Open Source"),
            ("issues", "pack-link/issues", "Issues", "Open Issues"),
            ("discord", "pack-link/discord", "Discord", "Open Discord"),
        ];
        let rows = links
            .into_iter()
            .filter_map(|(key, id, label, action)| {
                let url = url::Url::parse(project.links.get(key)?).ok()?;
                if url.scheme() != "https"
                    || url.host().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return None;
                }
                let link = control(id, action, !self.busy)
                    .on_workspace_action(cx, move |_, _, cx| cx.open_url(url.as_str()))
                    .role(Role::Link)
                    .gap_2()
                    .child(crate::icons::inherited_glyph("shortcut").size(px(14.)));
                Some(shell::setting_row().child(translate(label)).child(link))
            })
            .enumerate()
            .map(|(index, row)| shell::card_row(index > 0).child(row))
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(heading)
            .when(!rows.is_empty(), |panel| {
                panel.child(shell::card().children(rows))
            })
    }

    fn pack_view_dropdown(&self, state: &Creation, cx: &Context<Self>) -> Div {
        let value = translate(if state.pack_list_view { "List" } else { "Card" });
        let menu = (state.pack_menu == Some(PackMenu::View)).then(|| {
            let columns = self.pack_columns(state);
            let options = div()
                .id("pack-view-options")
                .accessibility_id("pack-view-options")
                .role(Role::RadioGroup)
                .aria_label(translate("Modpack view"))
                .flex()
                .flex_col()
                .children([("card", "Card", false), ("list", "List", true)].map(
                    |(key, label, list)| {
                        let option = menu_choice(
                            format!("pack-view/{key}"),
                            translate(label),
                            state.pack_list_view == list,
                        );
                        workspace_button_action(option, cx, move |this, _, cx| {
                            if let Some(Dialog::Add { creation, .. }) = this.creation_dialog_mut() {
                                creation.pack_menu = None;
                                if creation.pack_list_view != list {
                                    creation.pack_list_view = list;
                                    let scroll = &creation.results_scroll;
                                    let offset = -scroll.0.borrow().base_handle.offset().y;
                                    let row = if list {
                                        (offset / px(CARD_HEIGHT)) as usize * columns
                                    } else {
                                        (offset / px(LIST_HEIGHT)) as usize / columns
                                    };
                                    scroll.scroll_to_item(row, gpui::ScrollStrategy::Top);
                                }
                                cx.notify();
                            }
                        })
                    },
                ));
            div().child(options)
        });
        self.pack_dropdown(PackMenu::View, value, menu, cx)
            .w(px(88.))
            .flex_none()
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
                        if !cards {
                            return div().h(px(row_height)).child(
                                table::entry(
                                    ("pack-list-row", row),
                                    row > 0,
                                    this.pack_tile(creation, start, compact, cx),
                                )
                                .h_full(),
                            );
                        }
                        div()
                            .h(px(row_height))
                            .w_full()
                            .min_w_0()
                            .grid()
                            .grid_cols(columns as u16)
                            .gap(px(10.))
                            .pb(px(10.))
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
        let tile = if cards {
            div()
                .rounded(px(10.))
                .border_1()
                .border_color(color("controls.divider"))
        } else {
            table::row(cx, []).h_full().rounded(px(5.))
        }
        .id(("pack", index))
        .accessibility_id(format!("pack-result/{index}"))
        .role(Role::Button)
        .aria_label(project.name.clone())
        .aria_selected(selected)
        .flex()
        .flex_none()
        .min_w_0()
        .overflow_hidden()
        .when(cards, |tile| tile.bg(color("controls.card")))
        .when(selected && cards, |tile| tile.bg(color("window.selection")))
        .when(selected && !cards, |tile| {
            tile.text_color(color("window.accentText"))
        })
        .when(cards, |tile| tile.flex_col())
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
                            .text_color(table::row_text(selected && !cards, "window.mutedText"))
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
            tile.when(cards, |tile| tile.hover(|s| s.bg(color("window.hover")))),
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
