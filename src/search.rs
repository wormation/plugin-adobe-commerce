//! Magento `searchCriteria` helpers, ported from mage-remote-run's `utils.js`
//! (`parseFilterOption`, `buildSearchCriteria`, `buildSortCriteria`,
//! `buildPaginationCriteria` and `applyLocalSearchCriteria`).

use std::cmp::Ordering;

use serde_json::Value;

/// One `field <condition> value` filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub field: String,
    pub condition: String,
    pub value: String,
}

impl Filter {
    pub fn new(field: &str, value: &str, condition: &str) -> Self {
        Self {
            field: field.to_owned(),
            condition: condition.to_owned(),
            value: value.to_owned(),
        }
    }
}

/// Filters inside a group are OR-ed, groups are AND-ed (Magento semantics).
pub type FilterGroup = Vec<Filter>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sort {
    pub field: String,
    pub direction: String,
}

// Order matters: it mirrors the alternation order of the original regex
// `(<=|>=|<|>|=|!=|!~|~|\?|!|@@)`.
const SHORTHANDS: &[(&str, &str)] = &[
    ("<=", "lteq"),
    (">=", "gteq"),
    ("<", "lt"),
    (">", "gt"),
    ("=", "eq"),
    ("!=", "neq"),
    ("!~", "nlike"),
    ("~", "like"),
    ("?", "null"),
    ("!", "notnull"),
    ("@@", "finset"),
];

/// Parses a single filter expression such as `status=pending`, `price>=10`,
/// `name:like=%shirt%`, `sku~MH*`, `entity_id:in=1,2,3` or `email?`.
///
/// Returns `None` for an expression the original CLI would reject.
pub fn parse_filter(raw: &str) -> Option<Filter> {
    let text = raw.trim();
    let field_len = text
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'.')
        .count();
    if field_len == 0 {
        return None;
    }
    let field = &text[..field_len];
    let mut rest = &text[field_len..];

    let mut op_string = None;
    if let Some(after_colon) = rest.strip_prefix(':') {
        let op_len = after_colon
            .bytes()
            .take_while(|b| b.is_ascii_lowercase() || *b == b'!')
            .count();
        if op_len == 0 {
            return None;
        }
        op_string = Some(&after_colon[..op_len]);
        rest = &after_colon[op_len..];
    }

    let mut shorthand = None;
    let mut value = String::new();
    if !rest.is_empty() {
        let (symbol, condition) = SHORTHANDS
            .iter()
            .find(|(symbol, _)| rest.starts_with(symbol))?;
        shorthand = Some(*condition);
        value = rest[symbol.len()..].to_owned();
    }

    let condition = match (op_string, shorthand) {
        (Some(op), _) => {
            if op == "!in" {
                "nin".to_owned()
            } else {
                op.to_owned()
            }
        }
        (None, Some(condition)) => {
            if condition == "null" || condition == "notnull" {
                value = "1".to_owned();
            }
            condition.to_owned()
        }
        (None, None) => return None,
    };

    if (condition == "like" || condition == "nlike") && value.contains('*') {
        value = value.replace('*', "%");
    }

    Some(Filter {
        field: field.to_owned(),
        condition,
        value,
    })
}

/// Parses filter text: one filter group per line, alternatives inside a line
/// separated by `||`.
pub fn parse_filter_groups(text: &str) -> Result<Vec<FilterGroup>, String> {
    let mut groups = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let mut group = Vec::new();
        for part in line.split("||").map(str::trim) {
            match parse_filter(part) {
                Some(filter) => group.push(filter),
                None => {
                    return Err(format!(
                        "invalid filter \"{part}\": expected formats like field=value, field>value, field:like=%value%"
                    ));
                }
            }
        }
        groups.push(group);
    }
    Ok(groups)
}

/// Parses `field[:ASC|DESC]` entries separated by commas or new lines.
pub fn parse_sort(text: &str) -> Result<Vec<Sort>, String> {
    let mut sorts = Vec::new();
    for entry in text
        .split([',', '\n'])
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        let (field, direction) = match entry.split_once(':') {
            Some((field, direction)) if !direction.trim().is_empty() => {
                (field.trim(), direction.trim().to_ascii_uppercase())
            }
            Some((field, _)) => (field.trim(), "ASC".to_owned()),
            None => (entry, "ASC".to_owned()),
        };
        if field.is_empty() {
            return Err(format!(
                "invalid sort \"{entry}\": expected field or field:DESC"
            ));
        }
        if direction != "ASC" && direction != "DESC" {
            return Err(format!(
                "invalid sort direction \"{direction}\" for {field}: use ASC or DESC"
            ));
        }
        sorts.push(Sort {
            field: field.to_owned(),
            direction,
        });
    }
    Ok(sorts)
}

/// A complete `searchCriteria` request.
#[derive(Clone, Debug, Default)]
pub struct Criteria {
    pub groups: Vec<FilterGroup>,
    pub sorts: Vec<Sort>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

impl Criteria {
    pub fn add_filter(&mut self, field: &str, value: &str, condition: &str) {
        self.groups.push(vec![Filter::new(field, value, condition)]);
    }

    pub fn add_sort(&mut self, field: &str, direction: &str) {
        self.sorts.push(Sort {
            field: field.to_owned(),
            direction: direction.to_owned(),
        });
    }

    /// Uses indexes of equal width. Magento sorts decoded parameter names when
    /// it checks an OAuth 1.0a signature, RFC 5849 sorts the encoded names. The
    /// orders differ if `[1]` and `[10]` occur together.
    pub fn to_params(&self) -> Vec<(String, String)> {
        let mut params = Vec::new();
        if let Some(page) = self.page {
            params.push(("searchCriteria[currentPage]".to_owned(), page.to_string()));
        }
        if let Some(size) = self.page_size {
            params.push(("searchCriteria[pageSize]".to_owned(), size.to_string()));
        }
        for (group_index, group) in (first_index(self.groups.len())..).zip(&self.groups) {
            for (filter_index, filter) in (first_index(group.len())..).zip(group) {
                let prefix = format!(
                    "searchCriteria[filter_groups][{group_index}][filters][{filter_index}]"
                );
                params.push((format!("{prefix}[field]"), filter.field.clone()));
                params.push((format!("{prefix}[value]"), filter.value.clone()));
                params.push((
                    format!("{prefix}[condition_type]"),
                    filter.condition.clone(),
                ));
            }
        }
        for (index, sort) in (first_index(self.sorts.len())..).zip(&self.sorts) {
            params.push((
                format!("searchCriteria[sortOrders][{index}][field]"),
                sort.field.clone(),
            ));
            params.push((
                format!("searchCriteria[sortOrders][{index}][direction]"),
                sort.direction.clone(),
            ));
        }
        params
    }
}

/// The first of `len` consecutive indexes with the same number of digits:
/// 0 for up to 10 entries, 10 for up to 90, 100 for up to 900.
fn first_index(len: usize) -> usize {
    let (mut first, mut end) = (0, 10);
    while len > end - first {
        first = end;
        end *= 10;
    }
    first
}

fn js_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn js_number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(f64::NAN),
        Some(Value::Bool(flag)) => f64::from(u8::from(*flag)),
        _ => f64::NAN,
    }
}

/// `%` matches any sequence, case-insensitive (SQL `LIKE` semantics).
fn like_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut p, mut t) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while t < text.len() {
        if p < pattern.len() && pattern[p] != '%' && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '%' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(star_index) = star {
            p = star_index + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '%' {
        p += 1;
    }
    p == pattern.len()
}

fn matches(item: &Value, filter: &Filter) -> bool {
    let item_value = item.get(&filter.field);
    let text = js_string(item_value);
    let present = !matches!(item_value, None | Some(Value::Null));
    match filter.condition.as_str() {
        "eq" => text == filter.value,
        "neq" => text != filter.value,
        "gt" => js_number(item_value) > js_number(Some(&Value::String(filter.value.clone()))),
        "gteq" => js_number(item_value) >= js_number(Some(&Value::String(filter.value.clone()))),
        "lt" => js_number(item_value) < js_number(Some(&Value::String(filter.value.clone()))),
        "lteq" => js_number(item_value) <= js_number(Some(&Value::String(filter.value.clone()))),
        "like" => like_match(&filter.value, &text),
        "nlike" => !like_match(&filter.value, &text),
        "in" => filter.value.split(',').map(str::trim).any(|v| v == text),
        "nin" => !filter.value.split(',').map(str::trim).any(|v| v == text),
        "null" => !present,
        "notnull" => present,
        "finset" => text.split(',').map(str::trim).any(|v| v == filter.value),
        _ => false,
    }
}

fn compare(a: Option<&Value>, b: Option<&Value>) -> Ordering {
    match (a, b) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => x
            .as_f64()
            .partial_cmp(&y.as_f64())
            .unwrap_or(Ordering::Equal),
        _ => js_string(a).cmp(&js_string(b)),
    }
}

/// Applies filters and sort orders locally, for endpoints without
/// `searchCriteria` support (websites, store groups and store views).
/// Pagination is applied when `page` and `page_size` are set.
pub fn apply_local(items: Vec<Value>, criteria: &Criteria) -> Vec<Value> {
    let mut result: Vec<Value> = items
        .into_iter()
        .filter(|item| {
            criteria
                .groups
                .iter()
                .all(|group| group.iter().any(|filter| matches(item, filter)))
        })
        .collect();
    if !criteria.sorts.is_empty() {
        result.sort_by(|a, b| {
            for sort in &criteria.sorts {
                let ordering = compare(a.get(&sort.field), b.get(&sort.field));
                let ordering = if sort.direction == "DESC" {
                    ordering.reverse()
                } else {
                    ordering
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            Ordering::Equal
        });
    }
    if criteria.page.is_some() || criteria.page_size.is_some() {
        let page = criteria.page.unwrap_or(1).max(1) as usize;
        let size = criteria.page_size.unwrap_or(20) as usize;
        result = result
            .into_iter()
            .skip((page - 1).saturating_mul(size))
            .take(size)
            .collect();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn f(field: &str, condition: &str, value: &str) -> Option<Filter> {
        Some(Filter::new(field, value, condition))
    }

    #[test]
    fn parses_shorthand_filters_like_the_cli() {
        assert_eq!(parse_filter("status=pending"), f("status", "eq", "pending"));
        assert_eq!(parse_filter("price>=10"), f("price", "gteq", "10"));
        assert_eq!(parse_filter("price<=10"), f("price", "lteq", "10"));
        assert_eq!(parse_filter("price>10"), f("price", "gt", "10"));
        assert_eq!(parse_filter("price<10"), f("price", "lt", "10"));
        assert_eq!(
            parse_filter("status!=canceled"),
            f("status", "neq", "canceled")
        );
        assert_eq!(parse_filter("sku~MH*"), f("sku", "like", "MH%"));
        assert_eq!(parse_filter("sku!~MH*"), f("sku", "nlike", "MH%"));
        assert_eq!(parse_filter("email?"), f("email", "null", "1"));
        assert_eq!(parse_filter("email!"), f("email", "notnull", "1"));
        assert_eq!(
            parse_filter("category_ids@@3"),
            f("category_ids", "finset", "3")
        );
        assert_eq!(parse_filter("a.b=c=d"), f("a.b", "eq", "c=d"));
    }

    #[test]
    fn parses_explicit_conditions() {
        assert_eq!(
            parse_filter("name:like=%shirt%"),
            f("name", "like", "%shirt%")
        );
        assert_eq!(
            parse_filter("entity_id:in=1,2,3"),
            f("entity_id", "in", "1,2,3")
        );
        assert_eq!(
            parse_filter("entity_id:!in=1,2"),
            f("entity_id", "nin", "1,2")
        );
        assert_eq!(parse_filter("name:like=*x*"), f("name", "like", "%x%"));
        assert_eq!(parse_filter("x:notnull"), f("x", "notnull", ""));
    }

    #[test]
    fn rejects_invalid_filters() {
        assert_eq!(parse_filter("status"), None);
        assert_eq!(parse_filter("=x"), None);
        assert_eq!(parse_filter("a b=c"), None);
        assert_eq!(parse_filter("a:=x"), None);
        assert!(parse_filter_groups("status=pending\nnope").is_err());
    }

    #[test]
    fn long_searches_sort_alike_encoded_and_decoded() {
        for (len, first) in [(0, 0), (10, 0), (11, 10), (90, 10), (91, 100), (900, 100)] {
            assert_eq!(first_index(len), first, "{len}");
        }
        for len in [1, 10, 11, 12, 90, 91] {
            let lines = vec!["id>1"; len];
            let mut criteria = Criteria {
                groups: parse_filter_groups(&lines.join("\n")).unwrap(),
                sorts: parse_sort(&vec!["id"; len].join(",")).unwrap(),
                ..Criteria::default()
            };
            criteria
                .groups
                .extend(parse_filter_groups(&lines.join("||")).unwrap());
            let mut decoded: Vec<_> = criteria.to_params().into_iter().map(|(k, _)| k).collect();
            let encode = |k: &String| k.replace('[', "%5B").replace(']', "%5D");
            decoded.sort();
            let mut encoded: Vec<_> = decoded.iter().map(encode).collect();
            encoded.sort();
            assert_eq!(
                encoded,
                decoded.iter().map(encode).collect::<Vec<_>>(),
                "{len}"
            );
        }
    }

    #[test]
    fn builds_filter_groups_and_sort_params() {
        let mut criteria = Criteria {
            groups: parse_filter_groups("status=pending || status=processing\n\ngrand_total>100")
                .unwrap(),
            sorts: parse_sort("created_at:desc, increment_id").unwrap(),
            page: Some(2),
            page_size: Some(50),
        };
        criteria.add_filter("store_id", "1", "eq");
        let params = criteria.to_params();
        let get = |key: &str| {
            params
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("searchCriteria[currentPage]"), Some("2"));
        assert_eq!(get("searchCriteria[pageSize]"), Some("50"));
        assert_eq!(
            get("searchCriteria[filter_groups][0][filters][1][value]"),
            Some("processing")
        );
        assert_eq!(
            get("searchCriteria[filter_groups][1][filters][0][condition_type]"),
            Some("gt")
        );
        assert_eq!(
            get("searchCriteria[filter_groups][2][filters][0][field]"),
            Some("store_id")
        );
        assert_eq!(
            get("searchCriteria[sortOrders][0][direction]"),
            Some("DESC")
        );
        assert_eq!(
            get("searchCriteria[sortOrders][1][field]"),
            Some("increment_id")
        );
        assert_eq!(get("searchCriteria[sortOrders][1][direction]"), Some("ASC"));
    }

    #[test]
    fn rejects_bad_sort_direction() {
        assert!(parse_sort("name:sideways").is_err());
        assert_eq!(parse_sort("").unwrap(), vec![]);
    }

    #[test]
    fn filters_sorts_and_pages_locally() {
        let items = vec![
            json!({"id": 1, "code": "base", "name": "Main Website"}),
            json!({"id": 2, "code": "b2b", "name": "B2B"}),
            json!({"id": 10, "code": "outlet", "name": "Outlet Store"}),
        ];
        let criteria = Criteria {
            groups: parse_filter_groups("name~*o*").unwrap(),
            sorts: parse_sort("id:DESC").unwrap(),
            ..Criteria::default()
        };
        let result = apply_local(items.clone(), &criteria);
        let ids: Vec<_> = result.iter().map(|v| v["id"].as_i64().unwrap()).collect();
        assert_eq!(ids, vec![10]);

        let criteria = Criteria {
            groups: parse_filter_groups("id>1").unwrap(),
            sorts: parse_sort("id").unwrap(),
            page: Some(2),
            page_size: Some(1),
        };
        let result = apply_local(items.clone(), &criteria);
        assert_eq!(result, vec![items[2].clone()]);

        let criteria = Criteria {
            groups: parse_filter_groups("code:in=base, outlet\nid!=1").unwrap(),
            ..Criteria::default()
        };
        assert_eq!(
            apply_local(items.clone(), &criteria),
            vec![items[2].clone()]
        );
    }

    #[test]
    fn like_matching_handles_wildcards() {
        assert!(like_match("%shirt%", "Blue Shirt XL"));
        assert!(like_match("mh%", "MH01"));
        assert!(!like_match("mh%", "XMH01"));
        assert!(like_match("a%c", "abbbc"));
        assert!(like_match("%", ""));
    }
}
