use super::*;
use crate::command;

fn all() -> impl Iterator<Item = Command> {
    COMMANDS.iter().map(|entry| entry.id)
}

#[test]
fn taxonomy_inventory_is_stable() {
    assert_eq!(
        all().filter(|&cmd| command::lister(cmd).is_some()).count(),
        13
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::replace_kind(cmd).is_some())
            .count(),
        6
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::close_confirm(cmd).is_some())
            .count(),
        2
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::location(cmd).is_some())
            .count(),
        15
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::theme_action(cmd).is_some())
            .count(),
        5
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::boundary_seek(cmd).is_some())
            .count(),
        14
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::boundary_delete(cmd).is_some())
            .count(),
        4
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::blank_line_seek(cmd).is_some())
            .count(),
        6
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::line_edit(cmd).is_some())
            .count(),
        9
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::write_code(cmd).is_some())
            .count(),
        12
    );
    assert_eq!(
        all().filter(|&cmd| command::scope(cmd).is_some()).count(),
        7
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::indent_mode(cmd).is_some())
            .count(),
        3
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::vertical_move(cmd).is_some())
            .count(),
        7
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::jump_move(cmd).is_some())
            .count(),
        6
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::clipboard_role(cmd).is_some())
            .count(),
        9
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::notepad_keeps_mark(cmd))
            .count(),
        9
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::agent_focus_allowed(cmd))
            .count(),
        12
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::requires_manual_input(cmd))
            .count(),
        5
    );
    assert_eq!(
        all().filter(|&cmd| command::is_macro_command(cmd)).count(),
        3
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::file_identity_query(cmd))
            .count(),
        2
    );
    assert_eq!(
        all().filter(|&cmd| command::keeps_completion(cmd)).count(),
        2
    );
    assert_eq!(
        all()
            .filter(|&cmd| command::selection_need(cmd) != command::SelectionNeed::Never)
            .count(),
        7
    );
}

#[test]
fn typed_intents_preserve_the_old_classifications() {
    assert_eq!(
        command::open_mode(InteractiveOpen),
        Some(command::OpenMode::Open)
    );
    assert_eq!(
        command::open_mode(InteractiveNew),
        Some(command::OpenMode::New)
    );
    assert_eq!(command::open_mode(Search), None);
    assert!(matches!(
        command::lister(SnippetLister),
        Some(command::Lister::Choices(command::ChoiceLister::Snippet))
    ));
    assert_eq!(
        command::replace_kind(ReplaceInRange),
        Some(command::ReplaceKind::Range)
    );
    assert_eq!(
        command::close_confirm(DeleteFileQuery),
        Some(command::CloseConfirm::Delete)
    );
    assert_eq!(
        command::close_confirm(KillBuffer),
        Some(command::CloseConfirm::Discard)
    );
    assert!(command::requires_manual_input(DeleteFileQuery));
    assert!(!command::requires_manual_input(Search));
    assert!(command::agent_focus_allowed(CommandLister));
    assert!(!command::agent_focus_allowed(Paste));
    assert!(command::notepad_keeps_mark(SnippetLister));
    assert!(!command::notepad_keeps_mark(CommandLister));
    assert_eq!(
        command::selection_need(PasteNext),
        command::SelectionNeed::Always
    );
    assert_eq!(
        command::selection_need(MultiPaste),
        command::SelectionNeed::IfNotChained
    );
    assert_eq!(command::selection_need(Copy), command::SelectionNeed::Never);
    assert!(command::extends_paste(PasteNext));
    assert!(!command::extends_paste(Paste));
    assert_eq!(
        command::boundary_seek(MoveRightAlphaNumericOrCamelBoundary),
        Some(command::BoundarySeek {
            right: true,
            kind: command::BoundaryKind::AlphaNumericOrCamel,
            camel: true,
        })
    );
    assert_eq!(
        command::boundary_seek(BackspaceAlphaNumericBoundary),
        Some(command::BoundarySeek {
            right: false,
            kind: command::BoundaryKind::AlphaNumeric,
            camel: false,
        })
    );
    assert_eq!(
        command::boundary_delete(SnipeBackwardWhitespaceOrTokenBoundary),
        Some(command::BoundaryDelete::SnipeBackward)
    );
    assert_eq!(
        command::boundary_delete(DeleteAlphaNumericBoundary),
        Some(command::BoundaryDelete::Between)
    );
    assert_eq!(
        command::blank_line_seek(MoveUpToBlankLineSkipWhitespace),
        Some(command::BlankLineSeek {
            forward: false,
            target: command::BlankTarget::Leading
        })
    );
    assert_eq!(
        command::blank_line_seek(MoveDownToBlankLineEnd),
        Some(command::BlankLineSeek {
            forward: true,
            target: command::BlankTarget::LineEnd
        })
    );
    assert_eq!(command::vertical_move(PageUp).unwrap().rows(40), 40);
    assert_eq!(command::vertical_move(MoveUp10).unwrap().rows(40), 10);
    assert_eq!(command::vertical_move(MoveDown).unwrap().rows(40), 1);
    assert_eq!(
        command::jump_move(GotoPrevJumpNoSkips),
        Some(command::JumpMove::PrevAll)
    );
    assert!(command::jump_move(GotoPrevJumpNoSkips).unwrap().previous());
    assert!(
        command::jump_move(GotoPrevJumpNoSkips)
            .unwrap()
            .include_sub()
    );
    assert!(
        command::jump_move(GotoFirstJumpSamePanelSticky)
            .unwrap()
            .sticky()
    );
    assert_eq!(command::prompt_label(Search, false), "Search");
    assert_eq!(command::prompt_label(ExecuteAnyCli, true), "Shell command");
    assert_eq!(command::prompt_label(ExecuteAnyCli, false), "Output buffer");
    let search = command::location(ListAllLocations).unwrap();
    assert!(search.prompt && !search.defs && !search.picker);
    let defs = command::location(JumpToDefinition).unwrap();
    assert!(defs.definition && defs.defs && defs.picker);
}
