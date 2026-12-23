//! Default desktop language resource. Unknown labels retain their original text.

pub(super) fn qicut_translate(text: &str) -> &str {
    include_str!("QiCut-zh-CN.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find_map(|(key, value)| (key == text).then_some(value))
        .unwrap_or(text)
}
