//! The tasks the conversation splits a demand into, and what each one waits for. The model keeps the list; that a part does not
//! start before what it needs is not left to it.
use crate::state::{Task, TaskStatus};

/// How many times an agent may fail at a task before the user is asked.
pub const MAX_ATTEMPTS: u32 = 2;

/// The task an agent was started for: its description begins with `#3`.
pub fn number(description: &str) -> Option<String> {
    let digits: String = description.trim_start().strip_prefix('#')?.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

fn find<'a>(tasks: &'a [Task], number: &str) -> Option<&'a Task> {
    tasks.iter().find(|t| t.id.as_deref() == Some(number))
}

/// Whether a task waits, through others, for itself.
fn circular(tasks: &[Task], number: &str) -> bool {
    let mut seen: Vec<&str> = vec![];
    let mut next: Vec<&str> = vec![number];
    while let Some(at) = next.pop() {
        for need in find(tasks, at).into_iter().flat_map(|t| &t.needs) {
            if need == number {
                return true;
            }
            if !seen.contains(&need.as_str()) {
                seen.push(need);
                next.push(need);
            }
        }
    }
    false
}

/// Why an agent cannot start on this task now, as the model is told. A need that is not in the list any more holds nothing.
pub fn held(tasks: &[Task], number: &str) -> Option<String> {
    if circular(tasks, number) {
        return Some(format!(
            "Task #{number} waits for itself, through the tasks it needs. Make the list again without the circle."
        ));
    }
    let open = |need: &String| find(tasks, need).filter(|t| t.status != TaskStatus::Completed);
    let open: Vec<String> = find(tasks, number)?
        .needs
        .iter()
        .filter_map(open)
        .map(|t| format!("#{} {}", t.id.as_deref().unwrap_or_default(), t.content))
        .collect();
    (!open.is_empty()).then(|| {
        format!("Task #{number} waits for {}. Start this agent only when that is completed.", open.join(" and "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, needs: &[&str], status: TaskStatus) -> Task {
        Task {
            id: Some(id.into()),
            content: format!("t{id}"),
            status,
            needs: needs.iter().map(|n| n.to_string()).collect(),
            owner: None,
        }
    }

    #[test]
    fn a_task_waits_for_what_it_needs() {
        use TaskStatus::*;
        let tasks = [
            task("1", &[], Completed),
            task("2", &[], InProgress),
            task("3", &["1", "2", "9"], Pending),
            task("4", &["1"], Pending),
        ];
        assert_eq!(
            held(&tasks, "3").unwrap(),
            "Task #3 waits for #2 t2. Start this agent only when that is completed."
        );
        assert!(["1", "2", "4", "7"].iter().all(|n| held(&tasks, n).is_none()));
    }

    #[test]
    fn a_circle_never_starts() {
        use TaskStatus::*;
        let tasks = [
            task("1", &["3"], Completed),
            task("2", &["1"], Pending),
            task("3", &["2"], Pending),
            task("4", &["3"], Pending),
        ];
        assert!(["1", "2", "3"].iter().all(|n| held(&tasks, n).unwrap().contains("circle")));
        // It is not in the circle: it only waits for it.
        assert!(held(&tasks, "4").unwrap().contains("waits for #3"));
    }

    #[test]
    fn the_number_is_at_the_start() {
        assert_eq!((number(" #12 Fix it").as_deref(), number("Fix #1"), number("#x")), (Some("12"), None, None));
    }
}
