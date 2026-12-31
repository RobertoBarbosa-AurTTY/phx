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

fn same(a: &Task, b: &Task) -> bool {
    if a.id.is_some() && b.id.is_some() { a.id == b.id } else { a.content == b.content }
}

/// The tasks that are still to be done in a work that began with the list `had`. Those of an earlier one count only when the
/// work went on with them.
pub fn left(had: &[Task], now: &[Task]) -> Vec<Task> {
    let before = |t: &Task| had.iter().find(|h| same(h, t));
    let goes_on = now.iter().any(|t| before(t).is_some_and(|h| h.status != t.status));
    let open = now.iter().filter(|t| t.status != TaskStatus::Completed && (goes_on || before(t).is_none()));
    open.cloned().collect()
}

/// What left the list without being done. Without numbers a task that was only written in other words cannot be told from
/// one that left, so there the list must be shorter too.
pub fn dropped(before: &[Task], now: &[Task]) -> Vec<String> {
    let gone = |t: &&Task| t.status != TaskStatus::Completed && !now.iter().any(|n| same(t, n));
    let numbered = before.iter().any(|t| t.id.is_some());
    // An empty list, or one with nothing of the last, is a new plan.
    if !numbered && (now.len() >= before.len() || !before.iter().any(|t| now.iter().any(|n| same(t, n)))) {
        return vec![];
    }
    before.iter().filter(gone).map(|t| t.content.clone()).collect()
}

/// What the model says it needs from the user, on a line of its own: `BLOCKED: which database?`
pub fn blocked(answer: &str) -> Option<String> {
    let line = answer
        .lines()
        .rev()
        .find_map(|l| l.trim_start_matches(['*', '`', '-', '>', '#', ' ']).strip_prefix("BLOCKED:"))?;
    Some(line.trim().trim_matches(['*', '`']).trim().to_string()).filter(|why| !why.is_empty())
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
    fn only_the_tasks_of_this_work_are_left() {
        use TaskStatus::*;
        let had = [task("1", &[], Completed), task("2", &[], Pending)];
        let ids = |tasks: Vec<Task>| tasks.into_iter().filter_map(|t| t.id).collect::<Vec<_>>();
        assert!(left(&had, &had).is_empty(), "an old one nobody touched");
        let now = [had[0].clone(), had[1].clone(), task("3", &[], InProgress), task("4", &[], Completed)];
        assert_eq!(ids(left(&had, &now)), ["3"]);
        let plan = [task("1", &[], Pending), task("2", &[], Pending)];
        let now = [task("1", &[], Completed), task("2", &[], Pending)];
        assert_eq!(ids(left(&plan, &now)), ["2"], "the work goes on with the plan of before");
    }

    #[test]
    fn a_task_that_leaves_undone_is_told() {
        use TaskStatus::*;
        let with = [task("1", &[], Completed), task("2", &[], Pending), task("3", &[], InProgress)];
        assert_eq!(dropped(&with, &with[..1]), ["t2", "t3"]);
        assert!(dropped(&with[..1], &[]).is_empty(), "it was done");
        let plain = |name: &str, status| Task { content: name.into(), status, ..Task::default() };
        let (a, b) = (plain("a", Completed), plain("b", Pending));
        assert_eq!(dropped(&[a.clone(), b.clone()], std::slice::from_ref(&a)), ["b"]);
        assert!(dropped(&[a.clone(), b.clone()], &[a, plain("b, better said", Pending)]).is_empty());
        assert!(dropped(&[b], &[]).is_empty(), "a new plan");
    }

    #[test]
    fn what_only_the_user_can_decide() {
        assert_eq!(blocked("Did the rest.\n**BLOCKED: which database?**").as_deref(), Some("which database?"));
        assert_eq!((blocked("it was BLOCKED: x"), blocked("BLOCKED:")), (None, None));
    }

    #[test]
    fn the_number_is_at_the_start() {
        assert_eq!((number(" #12 Fix it").as_deref(), number("Fix #1"), number("#x")), (Some("12"), None, None));
    }
}
