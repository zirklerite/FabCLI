//! Cursor pagination shared by every multi-page search: the agents
//! searches (`library` filters, `sellers`) and `search --limit`. Fab's
//! search routes return `{"results": […], "cursors": {"next": …}}` and
//! no total, so the only way to know a result is complete is to follow
//! `next` until it runs out.

use crate::error::FabCliError;
use serde_json::Value;
use std::collections::HashSet;

/// The rows of a cursor-paginated search, up to a limit.
pub struct Page {
    pub rows: Vec<Value>,
    /// More rows existed than the limit allowed.
    pub truncated: bool,
    /// Pages fetched.
    pub pages: u32,
    /// The first page's body without its `results` (aggregations etc.).
    pub head: Value,
}

impl Page {
    /// The `meta` every limited search prints: `{count, truncated}`.
    pub fn meta(&self) -> Value {
        serde_json::json!({ "count": self.rows.len(), "truncated": self.truncated })
    }
}

/// Follow `cursors.next`, starting at `start`, until `limit` rows are
/// in or no next page remains. `fetch` gets each page's cursor (`None`
/// for the first page unless `start` is given). A row whose `uid` was
/// already collected is dropped before it counts. A page error ends
/// the walk with that error; a repeated cursor ends it with an error
/// rather than loop.
pub async fn walk(
    limit: usize,
    start: Option<String>,
    context: &str,
    mut fetch: impl AsyncFnMut(Option<String>) -> Result<Value, FabCliError>,
) -> Result<Page, FabCliError> {
    let mut rows = Vec::new();
    let mut uids = HashSet::new();
    let mut cursors: HashSet<String> = start.iter().cloned().collect();
    let mut cursor = start;
    let mut pages = 0;
    let mut head = Value::Null;
    let truncated = loop {
        let mut page = fetch(cursor.take()).await?;
        pages += 1;
        if let Some(Value::Array(results)) = page.get_mut("results").map(Value::take) {
            for row in results {
                let uid = row.get("uid").and_then(Value::as_str);
                if uid.is_none_or(|u| uids.insert(u.to_string())) {
                    rows.push(row);
                }
            }
        }
        let next = page
            .get("cursors")
            .and_then(|c| c.get("next"))
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        if pages == 1 {
            head = page;
        }
        if rows.len() >= limit {
            break rows.len() > limit || next.is_some();
        }
        match next {
            Some(n) if cursors.insert(n.clone()) => cursor = Some(n),
            Some(_) => {
                return Err(FabCliError::Generic(format!(
                    "{context}: Fab repeated a page cursor"
                )))
            }
            None => break false,
        }
    };
    rows.truncate(limit);
    Ok(Page {
        rows,
        truncated,
        pages,
        head,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A fake search: page `i` holds `pages[i]`'s UIDs and points at
    /// page `i + 1` (cursor `"c<i+1>"`) unless it is the last.
    fn fake(
        pages: Vec<Vec<&'static str>>,
    ) -> impl AsyncFnMut(Option<String>) -> Result<Value, FabCliError> {
        async move |cursor: Option<String>| {
            let i: usize = cursor.map_or(0, |c| c[1..].parse().unwrap());
            let next = (i + 1 < pages.len()).then(|| format!("c{}", i + 1));
            let rows: Vec<Value> = pages[i].iter().map(|u| json!({"uid": u})).collect();
            Ok(json!({"results": rows, "cursors": {"next": next}, "aggregations": i}))
        }
    }

    fn uids(page: &Page) -> Vec<&str> {
        page.rows
            .iter()
            .map(|r| r["uid"].as_str().unwrap())
            .collect()
    }

    async fn run(limit: usize, pages: Vec<Vec<&'static str>>) -> Result<Page, FabCliError> {
        walk(limit, None, "test", fake(pages)).await
    }

    #[tokio::test]
    async fn one_page() {
        let p = run(10, vec![vec!["a", "b"]]).await.unwrap();
        assert_eq!((uids(&p), p.truncated, p.pages), (vec!["a", "b"], false, 1));
        assert_eq!(p.head["aggregations"], 0);
        assert!(p.head.get("results").is_some_and(|r| r.is_null()));
    }

    #[tokio::test]
    async fn several_pages_until_the_end() {
        let p = run(10, vec![vec!["a", "b"], vec!["c"], vec!["d"]])
            .await
            .unwrap();
        assert_eq!(
            (uids(&p), p.truncated, p.pages),
            (vec!["a", "b", "c", "d"], false, 3)
        );
        // The head is the first page's.
        assert_eq!(p.head["aggregations"], 0);
    }

    #[tokio::test]
    async fn limit_hit_mid_page_is_truncated() {
        let p = run(3, vec![vec!["a", "b"], vec!["c", "d"], vec!["e"]])
            .await
            .unwrap();
        assert_eq!(
            (uids(&p), p.truncated, p.pages),
            (vec!["a", "b", "c"], true, 2)
        );
    }

    #[tokio::test]
    async fn limit_equal_to_total() {
        // The last page: nothing more exists.
        let p = run(3, vec![vec!["a", "b"], vec!["c"]]).await.unwrap();
        assert_eq!((p.rows.len(), p.truncated), (3, false));
        // A page boundary with a next page left: more may exist.
        let p = run(2, vec![vec!["a", "b"], vec!["c"]]).await.unwrap();
        assert_eq!((p.rows.len(), p.truncated, p.pages), (2, true, 1));
    }

    #[tokio::test]
    async fn duplicate_uid_across_pages_is_dropped_before_counting() {
        let p = run(3, vec![vec!["a", "b"], vec!["b", "c"]]).await.unwrap();
        assert_eq!((uids(&p), p.truncated), (vec!["a", "b", "c"], false));
    }

    #[tokio::test]
    async fn rows_without_uid_are_kept() {
        let fetch = async |_: Option<String>| -> Result<Value, FabCliError> {
            Ok(
                json!({"results": [{"sellerId": "x"}, {"sellerId": "x"}], "cursors": {"next": null}}),
            )
        };
        let p = walk(10, None, "test", fetch).await.unwrap();
        assert_eq!(p.rows.len(), 2);
    }

    #[tokio::test]
    async fn repeated_cursor_is_an_error() {
        let fetch = async |_: Option<String>| -> Result<Value, FabCliError> {
            Ok(json!({"results": [], "cursors": {"next": "same"}}))
        };
        let err = walk(10, None, "test", fetch).await.err().unwrap();
        assert!(err.to_string().contains("repeated a page cursor"), "{err}");
        // The start cursor counts as seen.
        let fetch = async |_: Option<String>| -> Result<Value, FabCliError> {
            Ok(json!({"results": [], "cursors": {"next": "s"}}))
        };
        assert!(walk(10, Some("s".into()), "test", fetch).await.is_err());
    }

    #[tokio::test]
    async fn start_cursor_is_the_first_page() {
        let p = walk(
            10,
            Some("c1".into()),
            "test",
            fake(vec![vec!["a"], vec!["b"], vec!["c"]]),
        )
        .await
        .unwrap();
        assert_eq!((uids(&p), p.pages), (vec!["b", "c"], 2));
    }

    #[tokio::test]
    async fn page_error_ends_the_walk() {
        let mut calls = 0;
        let fetch = async |_: Option<String>| -> Result<Value, FabCliError> {
            calls += 1;
            if calls == 2 {
                return Err(FabCliError::Generic("HTTP 500".into()));
            }
            Ok(json!({"results": [{"uid": "a"}], "cursors": {"next": "n"}}))
        };
        let err = walk(10, None, "test", fetch).await.err().unwrap();
        assert!(err.to_string().contains("HTTP 500"), "{err}");
    }
}
