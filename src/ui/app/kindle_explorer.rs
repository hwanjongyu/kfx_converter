use std::sync::Arc;

use super::KindleStudio;
use super::components::{render_pill_badge, render_progress_bar};
use crate::state::{EpubSortField, KindleFile};
use crate::theme::Theme;
use gpui::*;

impl KindleStudio {
    /// Renders the Connected Kindle Library Pane (Storage Meter, Format Filters, Book List, Delete).
    pub(super) fn render_kindle_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_offline = !self.device.connected;
        let active_filter = self.filter_format.as_deref().unwrap_or("ALL");

        let (counts, filtered_indices) = self.cached_explorer_view();
        let file_count = filtered_indices.len();

        let free_gb = (self.device.total_gb - self.device.used_gb).max(0.0);
        let used_pct = if self.device.total_gb > 0.0 {
            (self.device.used_gb / self.device.total_gb * 100.0) as u32
        } else {
            0
        };
        let used_fraction = if self.device.total_gb > 0.0 {
            (self.device.used_gb / self.device.total_gb).clamp(0.0, 1.0)
        } else {
            0.0
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .p_4()
            .gap_4()
            // Pane Header
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .child("📚 Kindle Device Library"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(Theme::text_muted())
                            .child(if is_offline {
                                "Disconnected".to_string()
                            } else {
                                format!("Total {} books (Filtered: {})", counts.all, file_count)
                            }),
                    ),
            )
            // Storage Overview Card (when connected)
            .children(if !is_offline {
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .p_3()
                        .gap_1p5()
                        .rounded_lg()
                        .bg(Theme::bg_card())
                        .border_1()
                        .border_color(Theme::border())
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(Theme::text_primary())
                                        .child(format!("Used: {}%", used_pct)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Theme::text_muted())
                                        .child(format!("Free {:.1} GB / Total {:.1} GB", free_gb, self.device.total_gb)),
                                ),
                        )
                        .child(render_progress_bar(
                            None,
                            px(6.0),
                            Theme::border(),
                            if used_pct > 85 {
                                Theme::accent_red()
                            } else {
                                Theme::accent_green()
                            },
                            used_fraction,
                        )),
                )
            } else {
                None
            })
            // Filter Chips Bar
            .children(if !is_offline {
                let dark_fg = hsla(0.0, 0.0, 0.0, 1.0);
                let chips = [
                    ("f_all", None, format!("All ({})", counts.all), Theme::accent_amber(), dark_fg),
                    ("f_kfx", Some("KFX"), format!("KFX ({})", counts.kfx), Theme::accent_amber(), dark_fg),
                    ("f_wordwise", Some("WORDWISE"), format!("Word Wise ({})", counts.word_wise), Theme::accent_purple(), Theme::text_primary()),
                    ("f_azw3", Some("AZW3"), format!("AZW3 ({})", counts.azw3), Theme::accent_blue(), dark_fg),
                    ("f_mobi", Some("MOBI"), format!("MOBI ({})", counts.mobi), Theme::accent_purple(), dark_fg),
                ];
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .children(chips.into_iter().map(|(id, filter_val, label, bg, fg)| {
                            let is_active = active_filter == filter_val.unwrap_or("ALL");
                            div()
                                .id(id)
                                .px_2p5()
                                .py_1()
                                .rounded_full()
                                .cursor_pointer()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .bg(if is_active { bg } else { Theme::bg_card() })
                                .text_color(if is_active { fg } else { Theme::text_muted() })
                                .child(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.filter_format = filter_val.map(Into::into);
                                    cx.notify();
                                }))
                        })),
                )
            } else {
                None
            })
            // Book List or Empty States
            .child(
                if is_offline {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .p_8()
                        .rounded_xl()
                        .border_1()
                        .border_color(Theme::border())
                        .bg(Theme::bg_card())
                        .gap_2p5()
                        .child(div().text_3xl().child("🔌"))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(Theme::text_primary())
                                .child("Waiting for Kindle Device Connection"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .child("Connect your Kindle via USB cable to view and manage books in real time."),
                        )
                        .child(
                            div()
                                .id("btn_reconnect_pane")
                                .cursor_pointer()
                                .mt_2()
                                .px_3p5()
                                .py_1()
                                .rounded_md()
                                .bg(Theme::accent_amber())
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hsla(0.0, 0.0, 0.0, 1.0))
                                .child("🔄 Recheck Connection")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_device(cx);
                                })),
                        )
                        .into_any_element()
                } else if filtered_indices.is_empty() {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .p_8()
                        .rounded_xl()
                        .border_1()
                        .border_color(Theme::border())
                        .bg(Theme::bg_card())
                        .gap_2()
                        .child(div().text_2xl().child("📚"))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(Theme::text_primary())
                                .child("No matching books found"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .child("Convert and sync EPUB books from the left pane."),
                        )
                        .into_any_element()
                } else {
                    let view = cx.entity().downgrade();
                    let indices = Arc::clone(&filtered_indices);
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .w_full()
                        .min_h_0()
                        .overflow_hidden()
                        .rounded_xl()
                        .bg(Theme::bg_card())
                        .border_1()
                        .border_color(Theme::border())
                        .child(self.render_kindle_table_column_headers(cx))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .w_full()
                                .min_h_0()
                                .overflow_hidden()
                                .p_2()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("kindle_files_list_scroll")
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .overflow_hidden()
                                        .child(
                                            uniform_list(
                                                "kindle_files_uniform_list",
                                                indices.len(),
                                                cx.processor(move |this, range: std::ops::Range<usize>, _window, _cx| {
                                                    range
                                                        .filter_map(|r_idx| {
                                                            let &file_idx = indices.get(r_idx)?;
                                                            let file = this.files.get(file_idx)?;
                                                            let is_confirming =
                                                                this.confirm_delete_file.as_deref()
                                                                    == Some(
                                                                        file.full_path.as_path(),
                                                                    );
                                                            Some(Self::render_kindle_file_row(
                                                                file,
                                                                &view,
                                                                is_confirming,
                                                            ))
                                                        })
                                                        .collect()
                                                }),
                                            )
                                            .track_scroll(self.explorer_scroll_handle.clone())
                                            .flex_1()
                                            .min_w_0()
                                            .h_full(),
                                        )
                                )
                                .child(
                                    self.render_custom_scrollbar(&self.explorer_scroll_handle, filtered_indices.len(), px(48.0), "kindle", cx)
                                )
                        )
                        .into_any_element()
                }
            )
    }

    /// Renders sortable column headers for the connected Kindle explorer table.
    pub(super) fn render_kindle_table_column_headers(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        const COLS: [(&str, EpubSortField, Option<f32>); 5] = [
            ("Format", EpubSortField::Status, Some(70.0)),
            ("Title", EpubSortField::Title, None),
            ("Author", EpubSortField::Author, Some(130.0)),
            ("Size", EpubSortField::FileSize, Some(65.0)),
            ("Date", EpubSortField::DateModified, Some(75.0)),
        ];
        div()
            .flex()
            .items_center()
            .w_full()
            .h(px(32.0))
            .px_3()
            .bg(Theme::bg_card_hover())
            .border_b_1()
            .border_color(Theme::border())
            .gap_2()
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .children(COLS.into_iter().map(|(label, field, width)| {
                let cell = match width {
                    Some(w) => div().w(px(w)).flex_shrink_0().min_w_0(),
                    None => div().flex_1().min_w_0(),
                };
                self.render_explorer_sort_column_cell(label, field, cell, cx)
            }))
            // Action + Scrollbar spacers
            .child(div().w(px(68.0)).flex_shrink_0())
            .child(div().w(px(14.0)).flex_shrink_0())
    }

    /// Renders a single Kindle file row with strict 48px height for virtualization.
    pub(super) fn render_kindle_file_row(
        file: &KindleFile,
        view: &WeakEntity<Self>,
        is_confirming: bool,
    ) -> AnyElement {
        let badge_bg = match file.format.as_str() {
            "KFX" => Theme::accent_amber(),
            "AZW3" => Theme::accent_blue(),
            "MOBI" => Theme::accent_purple(),
            _ => Theme::text_muted(),
        };

        let view_del = view.clone();
        let f_del = file.full_path.clone();

        div()
            .w_full()
            .h(px(48.0))
            .pb(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .h(px(44.0))
                    .px_3()
                    .rounded_md()
                    .bg(Theme::bg_card())
                    .border_1()
                    .border_color(Theme::border())
                    .gap_2()
                    // 1. Format & Word Wise badges
                    .child(
                        div()
                            .w(px(70.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(render_pill_badge(
                                file.format.clone(),
                                badge_bg,
                                hsla(0.0, 0.0, 0.0, 1.0),
                            ))
                            .children(file.has_word_wise.then(|| {
                                render_pill_badge(
                                    "WW",
                                    Theme::accent_purple(),
                                    Theme::text_primary(),
                                )
                            })),
                    )
                    // 2. Title
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .truncate()
                            .child(file.title.clone()),
                    )
                    // 3. Author
                    .child(
                        div()
                            .w(px(130.0))
                            .flex_shrink_0()
                            .min_w_0()
                            .overflow_hidden()
                            .text_xs()
                            .text_color(Theme::text_muted())
                            .truncate()
                            .child(file.author.clone()),
                    )
                    // 4. Size
                    .child(
                        div()
                            .w(px(65.0))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(Theme::text_muted())
                            .child(file.size_formatted.clone()),
                    )
                    // 5. Date
                    .child(
                        div()
                            .w(px(75.0))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(Theme::text_muted())
                            .child(file.modified.clone()),
                    )
                    // 6. Delete Action Button
                    .child(
                        div()
                            .w(px(68.0))
                            .flex_shrink_0()
                            .flex()
                            .justify_end()
                            .child(
                                div()
                                    .id(ElementId::Name(
                                        format!("del_{}", f_del.to_string_lossy()).into(),
                                    ))
                                    .cursor_pointer()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(if is_confirming {
                                        Theme::accent_red()
                                    } else {
                                        Theme::bg_card_hover()
                                    })
                                    .text_xs()
                                    .text_color(if is_confirming {
                                        Theme::bg_root()
                                    } else {
                                        Theme::accent_red()
                                    })
                                    .child(if is_confirming { "Confirm?" } else { "🗑" })
                                    .on_click(move |_ev, _window, cx| {
                                        view_del
                                            .update(cx, |this, cx| {
                                                if this.confirm_delete_file.as_deref()
                                                    == Some(f_del.as_path())
                                                {
                                                    this.confirm_delete_file = None;
                                                    this.delete_file(&f_del, cx);
                                                } else {
                                                    this.confirm_delete_file = Some(f_del.clone());
                                                    cx.notify();
                                                }
                                            })
                                            .ok();
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }
}
