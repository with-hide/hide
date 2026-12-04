//! A Hide Bot thread's projects (operator decision 2026-12-04, drawing ⑫):
//! the project whose checkout holds a file the thread's bot opened is one
//! of them, recorded once.

use super::desk_own_desk::{agent_open, desk_runtime_with_other};

#[test]
fn a_file_the_thread_s_bot_opens_records_its_project_on_the_thread_once() {
    let (mut runtime, other, _) = desk_runtime_with_other("thread-projects-open");
    let thread = runtime.test_thread();
    let owner = runtime
        .snapshot
        .navigator
        .workspaces
        .iter()
        .find(|workspace| {
            workspace
                .checkouts
                .iter()
                .any(|checkout| other.starts_with(&checkout.path))
        })
        .map(|workspace| (workspace.id.clone(), workspace.label.clone()))
        .expect("the second checkout's project");
    let recorded = |runtime: &crate::runtime::Runtime| {
        runtime
            .snapshot
            .desk_threads
            .as_deref()
            .expect("threads")
            .rows
            .iter()
            .find(|row| row.number == thread)
            .expect("the thread's row")
            .projects
            .iter()
            .map(|project| (project.id.clone(), project.label.clone()))
            .collect::<Vec<_>>()
    };
    runtime.compose_desk_sections();
    assert!(recorded(&runtime).is_empty());

    for (name, request) in [("plan.md", "r-1"), ("notes.md", "r-2")] {
        let file = other.join(name);
        std::fs::write(&file, "words\n").expect("fixture");
        agent_open(&mut runtime, request, &file).expect("Desk opens a file of a project");
    }
    assert_eq!(recorded(&runtime), [owner], "its row names it, once");
}
