use tauri::State;
use crate::app_state::AppState;
use crate::engine::drc;
use crate::engine::pads::{board_pads, load_footprint_defs};

#[tauri::command]
pub async fn run_drc(
    state: State<'_, AppState>,
) -> Result<Vec<drc::DRCViolation>, String> {
    // Clone first: the board lock must not be held across the library await.
    let board = state.board.read().clone();
    let defs = load_footprint_defs(state.library.as_ref(), &board).await?;
    let pads = board_pads(&board, &defs);
    Ok(drc::run_drc_checks(&board, &pads))
}

#[tauri::command]
pub fn get_drc_settings(
    state: State<AppState>,
) -> Result<crate::model::pcb::DesignRules, String> {
    let board = state.board.read();
    Ok(board.design_rules.clone())
}

#[tauri::command]
pub fn update_drc_settings(
    state: State<AppState>,
    rules: crate::model::pcb::DesignRules,
) -> Result<(), String> {
    let mut board = state.board.write();
    board.design_rules = rules;
    Ok(())
}
