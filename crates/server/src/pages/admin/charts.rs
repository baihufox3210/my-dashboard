//! Charts as HTML. Every one has a label under the pointer and its numbers in a table.

use baihu_core::text::thousands;
use maud::{Html, html};

pub struct Column {
    /// The whole name, for the label and the table.
    pub name: String,
    /// Under the chart; empty for most columns when there are many.
    pub tick: String,
    pub values: Vec<i64>,
}

/// The distance between two lines of the axis and where it ends: three or four round steps.
fn axis(most: i64) -> (i64, i64) {
    let most = most.max(1);
    let mut unit = 1;
    loop {
        for step in [unit, 2 * unit, 5 * unit] {
            if step * 4 >= most {
                return (step, (most + step - 1) / step * step);
            }
        }
        unit *= 10;
    }
}

/// Columns over time. `series` names what is counted; with more than one there is a legend.
pub fn columns(title: &str, unit: &str, series: &[&str], items: &[Column]) -> Html {
    let most = items.iter().flat_map(|item| &item.values).copied().max().unwrap_or(0);
    let (step, top) = axis(most);
    html! {
        figure.chart {
            figcaption lang="ja" { (title) }
            @if series.len() > 1 { p.legend { @for name in series { span { i {} (name) } } } }
            div.plot style=(format!("--top:{top}")) {
                @for line in (step..=top).step_by(step as usize) { span.rule style=(format!("--v:{line}")) { (thousands(line)) } }
                ol {
                    @for (index, item) in items.iter().enumerate() {
                        li style=(format!("--x:{:.3}", (index as f64 + 0.5) / items.len() as f64)) {
                            @for value in &item.values { b style=(format!("--v:{value}")) {} }
                            span style=(format!("--v:{}", item.values.iter().max().copied().unwrap_or(0))) {
                                @for (index, value) in item.values.iter().enumerate() {
                                    @if index > 0 { "，" }
                                    @if series.len() > 1 { (series[index]) " " }
                                    strong { (thousands(*value)) } " " (unit)
                                }
                                small { (item.name) }
                            }
                        }
                    }
                }
            }
            ol.ticks aria-hidden="true" { @for item in items { li { (item.tick) } } }
            details.numbers {
                summary { "看成表格" }
                div.table {
                    table {
                        thead { tr { th { "時間" } @for name in series { th.right { (name) } } } }
                        tbody { @for item in items { tr { td { (item.name) } @for value in &item.values { td.right { (thousands(*value)) } } } } }
                    }
                }
            }
        }
    }
}

pub struct Bar {
    pub name: String,
    pub href: Option<String>,
    pub value: i64,
    /// Shown under the pointer.
    pub note: String,
}

/// Bars that share one start, longest first.
pub fn bars(title: &str, unit: &str, items: &[Bar]) -> Html {
    let most = items.iter().map(|item| item.value).max().unwrap_or(1).max(1);
    html! {
        figure.bars {
            figcaption lang="ja" { (title) }
            @if items.is_empty() { p.empty { "還沒有紀錄。" } }
            ol {
                @for item in items {
                    li title=(if item.note.is_empty() { format!("{} {unit}", thousands(item.value)) } else { item.note.clone() }) {
                        span { @match &item.href { Some(href) => a href=(href) { (item.name) }, None => (item.name) } }
                        i style=(format!("--v:{:.4}", item.value as f64 / most as f64)) {}
                        b { (thousands(item.value)) }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_are_round() {
        for (most, expected) in [
            (0, (1, 1)),
            (1, (1, 1)),
            (3, (1, 3)),
            (5, (2, 6)),
            (12, (5, 15)),
            (33, (10, 40)),
            (45, (20, 60)),
            (180, (50, 200)),
            (1_234, (500, 1_500)),
        ] {
            assert_eq!(axis(most), expected, "{most}");
        }
    }

    #[test]
    fn names_are_escaped() {
        let column = Column { name: "<b>".into(), tick: String::new(), values: vec![1, 2] };
        let html = columns("發布", "篇", &["發布", "更新"], &[column]).into_string();
        assert!(html.contains("&lt;b&gt;") && !html.contains("<small><b>") && html.contains("class=\"legend\""));
        let html = bars("頁面", "次", &[Bar { name: "\"><i>".into(), href: None, value: 0, note: String::new() }]).into_string();
        assert!(html.contains("&quot;&gt;&lt;i&gt;") || html.contains("\"&gt;&lt;i&gt;"), "{html}");
    }
}
