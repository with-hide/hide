//! Disk sizes and the cleanup of a project's disk.

use super::{Written, assert_described, text, value};
use crate::model::{DiskUsageSnapshot, ProjectDiskLayersSnapshot, ProjectDiskSnapshot};
use crate::worktree_cleanup::{
    CellResult, CleanupCellSkip, CleanupOutcome, CleanupProgress, CleanupResultCode, CleanupRow,
    CleanupSnapshot, DiskCleanupPhase, InUse, InUseCode,
};
use hide_node_link::disk::{DiskLayers, Layer, LayerCell};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("WorktreeDisk", value(disk_usage_snapshot())),
        ("WorktreeDisk", value(DiskUsageSnapshot::default())),
        ("ProjectDisk", value(project_disk_snapshot())),
        ("ProjectDisk", value(ProjectDiskSnapshot::default())),
        ("DiskCleanup", value(cleanup_snapshot())),
        ("DiskCleanup", value(CleanupSnapshot::default())),
    ]
}

fn layer_cell() -> LayerCell {
    LayerCell {
        bytes: 1,
        folders: 1,
        largest_name: Some(text("largest_name")),
    }
}

fn disk_layers() -> DiskLayers {
    DiskLayers {
        build_cache: layer_cell(),
        dependencies: layer_cell(),
        other: layer_cell(),
        source_bytes: 1,
    }
}

pub(super) fn disk_usage_snapshot() -> DiskUsageSnapshot {
    DiskUsageSnapshot {
        measured_at_unix_ms: Some(1),
        path: Some(text("path")),
        total_bytes: Some(1),
        largest_child_name: Some(text("largest_child_name")),
        largest_child_bytes: Some(1),
        unavailable_reason: Some(text("unavailable_reason")),
        layers: Some(disk_layers()),
        volume_free_bytes: Some(1),
        volume_total_bytes: Some(1),
        folders: Default::default(),
    }
}

fn project_disk_layers_snapshot() -> ProjectDiskLayersSnapshot {
    ProjectDiskLayersSnapshot {
        build_cache: 1,
        dependencies: 1,
        source: 1,
        other: 1,
        shared_git: 1,
    }
}

pub(super) fn project_disk_snapshot() -> ProjectDiskSnapshot {
    ProjectDiskSnapshot {
        total_bytes: Some(1),
        unavailable_reason: Some(text("unavailable_reason")),
        measuring: true,
        queued: true,
        free_bytes: Some(1),
        volume_total_bytes: Some(1),
        confirmed_bytes: Some(1),
        layers: Some(project_disk_layers_snapshot()),
    }
}

fn in_use() -> InUse {
    InUse {
        code: InUseCode::AgentWorking,
        name: Some(text("name")),
        port: Some(1),
    }
}

fn cleanup_row() -> CleanupRow {
    CleanupRow {
        path: text("path"),
        branch: Some(text("branch")),
        head: Some(text("head")),
        is_main: true,
        exclusion: Default::default(),
        exclusion_code: Some(CleanupResultCode::Main),
        exclusion_count: Some(1),
        in_use: Some(in_use()),
        pane_count: 1,
        pane_ids: Default::default(),
        result: Some(CleanupOutcome::Removed),
        result_code: Some(CleanupResultCode::Main),
        bytes: Some(1),
        message: Default::default(),
    }
}

fn cleanup_progress() -> CleanupProgress {
    CleanupProgress { done: 1, total: 1 }
}

fn cell_result() -> CellResult {
    CellResult {
        path: text("path"),
        layer: Layer::BuildCache,
        outcome: CleanupOutcome::Removed,
        bytes: 1,
        folders: 1,
        reason_code: Some(CleanupCellSkip::InUse),
        reason: Default::default(),
    }
}

pub(super) fn cleanup_snapshot() -> CleanupSnapshot {
    CleanupSnapshot {
        id: 1,
        workspace_id: text("workspace_id"),
        repository_root: text("repository_root"),
        phase: DiskCleanupPhase::Loading,
        main_head: Some(text("main_head")),
        rows: vec![cleanup_row()],
        message: Some(text("message")),
        usage_error: Some(text("usage_error")),
        usage_ready: true,
        progress: Some(cleanup_progress()),
        cell_results: vec![cell_result()],
        free_bytes: Some(1),
        free_before: Some(1),
        free_after: Some(1),
        merge_proofs: Default::default(),
        merge_base: Default::default(),
    }
}
