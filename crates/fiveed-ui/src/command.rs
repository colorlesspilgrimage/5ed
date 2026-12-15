//! The command taxonomy: every place a `Command`'s role or option is needed
//! goes through this table and the typed intents derived from it.

use super::*;

/// How a prompt is listed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lister {
    Command,
    ProjectCommand,
    Agent,
    Buffers(BufferLister),
    Choices(ChoiceLister),
    Themes,
    Open(OpenMode),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BufferLister {
    Switch,
    Kill,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ChoiceLister {
    Jump,
    Complete,
    Snippet,
}

/// What an open prompt does with the chosen path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum OpenMode {
    Open,
    OpenOrNew,
    New,
    Other,
}

/// How a replace command picks its range and query.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ReplaceKind {
    Selection,
    Identifier,
    ToEnd,
    Range,
    Buffer,
    AllBuffers,
}

/// Which yes/no confirm a prompt is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CloseConfirm {
    Discard,
    Delete,
}

/// Where a location command gets the text it searches for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LocationQuery {
    Input,
    Identifier,
    Selection,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct LocationSpec {
    pub prompt: bool,
    pub query: LocationQuery,
    pub functions: bool,
    pub types: bool,
    pub definition: bool,
    pub substring: bool,
    pub folded: bool,
    pub local: bool,
    pub defs: bool,
    pub picker: bool,
}

impl LocationSpec {
    const NONE: Self = Self {
        prompt: false,
        query: LocationQuery::Input,
        functions: false,
        types: false,
        definition: false,
        substring: false,
        folded: false,
        local: false,
        defs: false,
        picker: false,
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ThemeAction {
    Lister,
    DefaultFolder,
    HotDirectory,
    Clear,
    CurrentBuffer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BoundaryKind {
    Token,
    Whitespace,
    WhitespaceOrToken,
    AlphaNumeric,
    AlphaNumericOrCamel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct BoundarySeek {
    pub right: bool,
    pub kind: BoundaryKind,
    pub camel: bool,
}

pub(super) const SNIPE_FORWARD: BoundarySeek = BoundarySeek {
    right: true,
    kind: BoundaryKind::WhitespaceOrToken,
    camel: false,
};
pub(super) const SNIPE_BACKWARD: BoundarySeek = BoundarySeek {
    right: false,
    kind: BoundaryKind::WhitespaceOrToken,
    camel: false,
};

/// What a boundary-deletion command does with the two boundaries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BoundaryDelete {
    SnipeBackward,
    SnipeForward,
    Between,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BlankTarget {
    LineStart,
    LineEnd,
    Leading,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct BlankLineSeek {
    pub forward: bool,
    pub target: BlankTarget,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CommentAction {
    Add,
    Remove,
    Toggle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LineEdit {
    Duplicate,
    Delete,
    Move { up: bool },
    Comment { action: CommentAction },
    Clean { all_lines: bool },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum WriteTag {
    Note,
    Todo,
    Hack,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum WriteCode {
    Insert(&'static [u8]),
    Tag(WriteTag),
    OpenBraces {
        close: &'static [u8],
    },
    Enclose {
        open: &'static [u8],
        close: &'static [u8],
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ScopeSelect {
    Surrounding,
    SurroundingMaximal,
    NextAbsolute,
    NextAfterCurrent,
    PrevAbsolute,
    PrevTopMost,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ScopeAction {
    Delete,
    Select(ScopeSelect),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum IndentMode {
    Line,
    Range,
    WholeFile,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum VerticalStep {
    Line,
    Ten,
    Page,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct VerticalMove {
    pub up: bool,
    pub step: VerticalStep,
}

impl VerticalMove {
    pub fn rows(self, viewport_rows: usize) -> usize {
        match self.step {
            VerticalStep::Line => 1,
            VerticalStep::Ten => 10,
            VerticalStep::Page => viewport_rows,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum JumpMove {
    Next,
    NextAll,
    Prev,
    PrevAll,
    First,
    FirstSticky,
}

impl JumpMove {
    pub fn previous(self) -> bool {
        matches!(self, Self::Prev | Self::PrevAll)
    }
    pub fn first(self) -> bool {
        matches!(self, Self::First | Self::FirstSticky)
    }
    pub fn include_sub(self) -> bool {
        matches!(self, Self::NextAll | Self::PrevAll)
    }
    pub fn sticky(self) -> bool {
        self == Self::FirstSticky
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PasteKind {
    New,
    Next,
    Multi,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct PasteIntent {
    pub kind: PasteKind,
    pub indents: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ClipboardRole {
    Clear,
    Collect,
    Paste(PasteIntent),
    MultiInteractive,
    MultiInteractiveQuick,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ClipboardPrompt {
    Collect,
    Interactive,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SelectionNeed {
    Always,
    IfNotChained,
    Never,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct CommandSpec {
    pub lister: Option<Lister>,
    pub replace: Option<ReplaceKind>,
    pub close_confirm: Option<CloseConfirm>,
    pub location: Option<LocationSpec>,
    pub theme: Option<ThemeAction>,
    pub boundary: Option<BoundarySeek>,
    pub boundary_delete: Option<BoundaryDelete>,
    pub blank_line: Option<BlankLineSeek>,
    pub line_edit: Option<LineEdit>,
    pub write_code: Option<WriteCode>,
    pub scope: Option<ScopeAction>,
    pub indent: Option<IndentMode>,
    pub vertical: Option<VerticalMove>,
    pub jump: Option<JumpMove>,
    pub clipboard: Option<ClipboardRole>,
    pub notepad_keeps_mark: bool,
    pub agent_focus_allowed: bool,
    pub manual_input: bool,
    pub macro_command: bool,
    pub file_identity_query: bool,
    pub keeps_completion: bool,
    pub selection: SelectionNeed,
}

impl CommandSpec {
    const NONE: Self = Self {
        lister: None,
        replace: None,
        close_confirm: None,
        location: None,
        theme: None,
        boundary: None,
        boundary_delete: None,
        blank_line: None,
        line_edit: None,
        write_code: None,
        scope: None,
        indent: None,
        vertical: None,
        jump: None,
        clipboard: None,
        notepad_keeps_mark: false,
        agent_focus_allowed: false,
        manual_input: false,
        macro_command: false,
        file_identity_query: false,
        keeps_completion: false,
        selection: SelectionNeed::Never,
    };
}

macro_rules! spec {
    (on: $($flag:ident),+ ; $($field:ident : $value:expr),* $(,)?) => {
        CommandSpec { $($flag: true,)* $($field: Some($value),)* ..CommandSpec::NONE }
    };
    (on: $($flag:ident),+ $(,)?) => {
        CommandSpec { $($flag: true,)* ..CommandSpec::NONE }
    };
    (selection: $selection:expr $(, $field:ident : $value:expr)* $(,)?) => {
        CommandSpec { selection: $selection, $($field: Some($value),)* ..CommandSpec::NONE }
    };
    ($($field:ident : $value:expr),* $(,)?) => {
        CommandSpec { $($field: Some($value),)* ..CommandSpec::NONE }
    };
}

macro_rules! loc {
    ($query:ident $(, $flag:ident)*) => {
        LocationSpec { query: LocationQuery::$query, $($flag: true,)* ..LocationSpec::NONE }
    };
}

macro_rules! seek {
    ($right:expr, $kind:ident, $camel:expr) => {
        BoundarySeek {
            right: $right,
            kind: BoundaryKind::$kind,
            camel: $camel,
        }
    };
}

macro_rules! blank {
    ($forward:expr, $target:ident) => {
        BlankLineSeek {
            forward: $forward,
            target: BlankTarget::$target,
        }
    };
}

macro_rules! paste {
    ($kind:ident, $indents:expr) => {
        ClipboardRole::Paste(PasteIntent {
            kind: PasteKind::$kind,
            indents: $indents,
        })
    };
}

/// The one table of what each command means. The match is exhaustive over
/// every generated `Command` variant so a new command must be classified here.
#[rustfmt::skip]
pub(super) fn spec(cmd: Command) -> CommandSpec {
    match cmd {
        AgentOpen => spec! { lister: Lister::Agent },
        AgentPaste => spec! { selection: SelectionNeed::Always },
        AutoIndentLineAtCursor => spec! { indent: IndentMode::Line },
        AutoIndentRange => spec! { indent: IndentMode::Range },
        AutoIndentWholeFile => spec! { indent: IndentMode::WholeFile },
        BackspaceAlphaNumericBoundary => spec! { boundary: seek!(false, AlphaNumeric, false), boundary_delete: BoundaryDelete::Between },
        BeginClipboardCollectionMode => spec! { clipboard: ClipboardRole::Collect },
        BuildInBuildPanel => spec! { on: agent_focus_allowed },
        ChangeActivePanel => spec! { on: agent_focus_allowed },
        ChangeActivePanelBackwards => spec! { on: agent_focus_allowed },
        CleanAllLines => spec! { line_edit: LineEdit::Clean { all_lines: true } },
        CleanTrailingWhitespace => spec! { line_edit: LineEdit::Clean { all_lines: false } },
        ClearAllThemes => spec! { theme: ThemeAction::Clear },
        ClearClipboard => spec! { clipboard: ClipboardRole::Clear },
        ClipboardRecordClip => spec! { selection: SelectionNeed::Always },
        ClosePanel => spec! { on: agent_focus_allowed },
        CommandLister => spec! { on: agent_focus_allowed; lister: Lister::Command },
        CommentLine => spec! { line_edit: LineEdit::Comment { action: CommentAction::Add } },
        CommentLineToggle => spec! { line_edit: LineEdit::Comment { action: CommentAction::Toggle } },
        DeleteAlphaNumericBoundary => spec! { boundary: seek!(true, AlphaNumeric, false), boundary_delete: BoundaryDelete::Between },
        DeleteCurrentScope => spec! { scope: ScopeAction::Delete },
        DeleteFileQuery => spec! { on: manual_input, file_identity_query; close_confirm: CloseConfirm::Delete },
        DeleteLine => spec! { line_edit: LineEdit::Delete },
        DuplicateLine => spec! { line_edit: LineEdit::Duplicate },
        Exit5ed => spec! { on: agent_focus_allowed, manual_input },
        GitOpen => spec! { on: agent_focus_allowed },
        GotoFirstJump => spec! { jump: JumpMove::First },
        GotoFirstJumpSamePanelSticky => spec! { jump: JumpMove::FirstSticky },
        GotoNextJump => spec! { jump: JumpMove::Next },
        GotoNextJumpNoSkips => spec! { jump: JumpMove::NextAll },
        GotoPrevJump => spec! { jump: JumpMove::Prev },
        GotoPrevJumpNoSkips => spec! { jump: JumpMove::PrevAll },
        If0Off => spec! { write_code: WriteCode::Enclose { open: b"#if 0", close: b"#endif" } },
        InteractiveKillBuffer => spec! { lister: Lister::Buffers(BufferLister::Kill) },
        InteractiveNew => spec! { lister: Lister::Open(OpenMode::New) },
        InteractiveOpen => spec! { lister: Lister::Open(OpenMode::Open) },
        InteractiveOpenOrNew => spec! { lister: Lister::Open(OpenMode::OpenOrNew) },
        InteractiveSwitchBuffer => spec! { on: agent_focus_allowed; lister: Lister::Buffers(BufferLister::Switch) },
        JumpToDefinition => spec! { location: loc!(Input, definition, defs, picker) },
        KeyboardMacroFinishRecording => spec! { on: macro_command },
        KeyboardMacroReplay => spec! { on: notepad_keeps_mark, macro_command },
        KeyboardMacroStartRecording => spec! { on: macro_command },
        KillBuffer => spec! { on: manual_input; close_confirm: CloseConfirm::Discard },
        ListAllFunctionsAllBuffers => spec! { location: loc!(Input, functions, defs) },
        ListAllFunctionsAllBuffersLister => spec! { location: loc!(Input, functions, defs, picker) },
        ListAllFunctionsCurrentBuffer => spec! { location: loc!(Input, functions, local, defs) },
        ListAllFunctionsCurrentBufferLister => spec! { location: loc!(Input, functions, local, defs, picker) },
        ListAllLocations => spec! { location: loc!(Input, prompt) },
        ListAllLocationsCaseInsensitive => spec! { location: loc!(Input, prompt, folded) },
        ListAllLocationsOfIdentifier => spec! { location: loc!(Identifier) },
        ListAllLocationsOfIdentifierCaseInsensitive => spec! { location: loc!(Identifier, folded) },
        ListAllLocationsOfSelection => spec! { location: loc!(Selection) },
        ListAllLocationsOfSelectionCaseInsensitive => spec! { location: loc!(Selection, folded) },
        ListAllLocationsOfTypeDefinition => spec! { location: loc!(Input, prompt, types) },
        ListAllLocationsOfTypeDefinitionOfIdentifier => spec! { location: loc!(Identifier, types) },
        ListAllSubstringLocations => spec! { location: loc!(Input, prompt, substring) },
        ListAllSubstringLocationsCaseInsensitive => spec! { location: loc!(Input, prompt, substring, folded) },
        LoadThemeCurrentBuffer => spec! { theme: ThemeAction::CurrentBuffer },
        LoadThemesDefaultFolder => spec! { theme: ThemeAction::DefaultFolder },
        LoadThemesHotDirectory => spec! { theme: ThemeAction::HotDirectory },
        MoveDown => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Line } },
        MoveDown10 => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Ten } },
        MoveDownTextual => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Line } },
        MoveDownToBlankLine => spec! { blank_line: blank!(true, LineStart) },
        MoveDownToBlankLineEnd => spec! { blank_line: blank!(true, LineEnd) },
        MoveDownToBlankLineSkipWhitespace => spec! { blank_line: blank!(true, Leading) },
        MoveLeftAlphaNumericBoundary => spec! { boundary: seek!(false, AlphaNumeric, false) },
        MoveLeftAlphaNumericOrCamelBoundary => spec! { boundary: seek!(false, AlphaNumericOrCamel, true) },
        MoveLeftTokenBoundary => spec! { boundary: seek!(false, Token, false) },
        MoveLeftWhitespaceBoundary => spec! { boundary: seek!(false, Whitespace, false) },
        MoveLeftWhitespaceOrTokenBoundary => spec! { boundary: seek!(false, WhitespaceOrToken, false) },
        MoveLineDown => spec! { line_edit: LineEdit::Move { up: false } },
        MoveLineUp => spec! { line_edit: LineEdit::Move { up: true } },
        MoveRightAlphaNumericBoundary => spec! { boundary: seek!(true, AlphaNumeric, false) },
        MoveRightAlphaNumericOrCamelBoundary => spec! { boundary: seek!(true, AlphaNumericOrCamel, true) },
        MoveRightTokenBoundary => spec! { boundary: seek!(true, Token, false) },
        MoveRightWhitespaceBoundary => spec! { boundary: seek!(true, Whitespace, false) },
        MoveRightWhitespaceOrTokenBoundary => spec! { boundary: seek!(true, WhitespaceOrToken, false) },
        MoveUp => spec! { vertical: VerticalMove { up: true, step: VerticalStep::Line } },
        MoveUp10 => spec! { vertical: VerticalMove { up: true, step: VerticalStep::Ten } },
        MoveUpToBlankLine => spec! { blank_line: blank!(false, LineStart) },
        MoveUpToBlankLineEnd => spec! { blank_line: blank!(false, LineEnd) },
        MoveUpToBlankLineSkipWhitespace => spec! { blank_line: blank!(false, Leading) },
        MultiPaste => spec! { selection: SelectionNeed::IfNotChained, clipboard: paste!(Multi, false) },
        MultiPasteInteractive => spec! { clipboard: ClipboardRole::MultiInteractive },
        MultiPasteInteractiveQuick => spec! { clipboard: ClipboardRole::MultiInteractiveQuick },
        OpenInOther => spec! { on: agent_focus_allowed; lister: Lister::Open(OpenMode::Other) },
        OpenLongBraces => spec! { write_code: WriteCode::OpenBraces { close: b"}" } },
        OpenLongBracesBreak => spec! { write_code: WriteCode::OpenBraces { close: b"}break;" } },
        OpenLongBracesSemicolon => spec! { write_code: WriteCode::OpenBraces { close: b"};" } },
        PageDown => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Page } },
        PageUp => spec! { vertical: VerticalMove { up: true, step: VerticalStep::Page } },
        Paste => spec! { selection: SelectionNeed::Always, clipboard: paste!(New, false) },
        PasteAndIndent => spec! { selection: SelectionNeed::Always, clipboard: paste!(New, true) },
        PasteNext => spec! { selection: SelectionNeed::Always, clipboard: paste!(Next, false) },
        PasteNextAndIndent => spec! { selection: SelectionNeed::Always, clipboard: paste!(Next, true) },
        PlaceInScope => spec! { write_code: WriteCode::Enclose { open: b"{", close: b"}" } },
        ProjectCommandLister => spec! { on: agent_focus_allowed; lister: Lister::ProjectCommand },
        ProjectFkeyCommand => spec! { on: manual_input },
        QueryReplace => spec! { replace: ReplaceKind::ToEnd },
        QueryReplaceIdentifier => spec! { replace: ReplaceKind::Identifier },
        QueryReplaceSelection => spec! { replace: ReplaceKind::Selection },
        QuickSwapBuffer => spec! { on: agent_focus_allowed },
        RenameFileQuery => spec! { on: manual_input, file_identity_query },
        ReplaceInAllBuffers => spec! { replace: ReplaceKind::AllBuffers },
        ReplaceInBuffer => spec! { replace: ReplaceKind::Buffer },
        ReplaceInRange => spec! { replace: ReplaceKind::Range },
        SelectAll => spec! { on: notepad_keeps_mark },
        SelectNextScopeAbsolute => spec! { on: notepad_keeps_mark; scope: ScopeAction::Select(ScopeSelect::NextAbsolute) },
        SelectNextScopeAfterCurrent => spec! { on: notepad_keeps_mark; scope: ScopeAction::Select(ScopeSelect::NextAfterCurrent) },
        SelectPrevScopeAbsolute => spec! { on: notepad_keeps_mark; scope: ScopeAction::Select(ScopeSelect::PrevAbsolute) },
        SelectPrevTopMostScope => spec! { on: notepad_keeps_mark; scope: ScopeAction::Select(ScopeSelect::PrevTopMost) },
        SelectSurroundingScope => spec! { on: notepad_keeps_mark; scope: ScopeAction::Select(ScopeSelect::Surrounding) },
        SelectSurroundingScopeMaximal => spec! { on: notepad_keeps_mark; scope: ScopeAction::Select(ScopeSelect::SurroundingMaximal) },
        SnipeBackwardWhitespaceOrTokenBoundary => spec! { boundary: seek!(false, WhitespaceOrToken, false), boundary_delete: BoundaryDelete::SnipeBackward },
        SnipeForwardWhitespaceOrTokenBoundary => spec! { boundary: seek!(true, WhitespaceOrToken, false), boundary_delete: BoundaryDelete::SnipeForward },
        SnippetLister => spec! { on: notepad_keeps_mark; lister: Lister::Choices(ChoiceLister::Snippet) },
        SwapPanels => spec! { on: agent_focus_allowed },
        ThemeLister => spec! { lister: Lister::Themes, theme: ThemeAction::Lister },
        UncommentLine => spec! { line_edit: LineEdit::Comment { action: CommentAction::Remove } },
        ViewJumpListWithLister => spec! { lister: Lister::Choices(ChoiceLister::Jump) },
        WordComplete => spec! { on: keeps_completion },
        WordCompleteDropDown => spec! { on: keeps_completion; lister: Lister::Choices(ChoiceLister::Complete) },
        WriteBlock => spec! { write_code: WriteCode::Enclose { open: b"/* ", close: b" */" } },
        WriteHack => spec! { write_code: WriteCode::Tag(WriteTag::Hack) },
        WriteNote => spec! { write_code: WriteCode::Tag(WriteTag::Note) },
        WriteSpace => spec! { write_code: WriteCode::Insert(b" ") },
        WriteTodo => spec! { write_code: WriteCode::Tag(WriteTag::Todo) },
        WriteUnderscore => spec! { write_code: WriteCode::Insert(b"_") },
        WriteZeroStruct => spec! { write_code: WriteCode::Insert(b" = {};") },
        #[rustfmt::skip]
        AgentClose | AgentCopyScreen | AgentFollowToggle | AgentOpen1 | AgentOpen2 | AgentOpen3 |
        AgentOpen4 | AgentScrollPageDown | AgentScrollPageUp | AllowMouse | BackspaceChar |
        BasicChangeActivePanel | BuildSearch | CenterView | ChangeToBuildPanel | ClickSetCursor |
        ClickSetCursorAndMark | ClickSetCursorIfLbutton | ClickSetMark | CloseAllCode |
        CloseBuildPanel | Copy | CursorMarkSwap | Cut | DecreaseFaceSize |
        DefaultFileExternallyModified | DefaultStartup | DefaultTryExit | DefaultViewInputHandler |
        DeleteChar | DeleteRange | ExecuteAnyCli | ExecutePreviousCli | GoToUserDirectory |
        GotoBeginningOfFile | GotoEndOfFile | GotoJumpAtCursor | GotoJumpAtCursorSamePanel |
        GotoLine | HideFilebar | HideScrollbar | IfReadOnlyGotoPosition |
        IfReadOnlyGotoPositionSamePanel | IncreaseFaceSize | JumpToDefinitionAtCursor |
        JumpToLastPoint | LeftAdjustView | LoadProject | MakeDirectoryQuery |
        MouseWheelChangeFaceSize | MouseWheelScroll | MoveLeft | MoveRight | OpenAllCode |
        OpenAllCodeRecursive | OpenFileInQuotes | OpenMatchingFileCpp | OpenPanelHsplit |
        OpenPanelVsplit | ProjectCommandF1 | ProjectCommandF10 | ProjectCommandF11 |
        ProjectCommandF12 | ProjectCommandF13 | ProjectCommandF14 | ProjectCommandF15 |
        ProjectCommandF16 | ProjectCommandF2 | ProjectCommandF3 | ProjectCommandF4 |
        ProjectCommandF5 | ProjectCommandF6 | ProjectCommandF7 | ProjectCommandF8 |
        ProjectCommandF9 | ProjectGoToRootDirectory | ProjectReprint | Redo | RedoAllBuffers |
        ReloadFromDisk | Reopen | ReverseSearch | ReverseSearchIdentifier | Save |
        SaveAllDirtyBuffers | SaveToQuery | Search | SearchIdentifier | SeekBeginningOfLine |
        SeekBeginningOfTextualLine | SeekEndOfLine | SeekEndOfTextualLine | SetEolModeFromContents |
        SetEolModeToBinary | SetEolModeToCrlf | SetEolModeToLf | SetFaceSize |
        SetFaceSizeThisBuffer | SetMark | SetModeToNotepadLike | SetModeToOriginal | ShowFilebar |
        ShowScrollbar | SuppressMouse | ToLowercase | ToUppercase | ToggleFilebar | ToggleFpsMeter |
        ToggleFullscreen | ToggleHighlightEnclosingScopes | ToggleHighlightLineAtCursor |
        ToggleLineNumbers | ToggleLineWrap | ToggleMouse | ToggleParenMatchingHelper |
        ToggleShowWhitespace | ToggleVirtualWhitespace | Undo | UndoAllBuffers |
        ViewBufferOtherPanel | WriteTextAndAutoIndent | WriteTextInput => CommandSpec::NONE,
    }
}

pub(super) fn lister(cmd: Command) -> Option<Lister> {
    spec(cmd).lister
}

pub(super) fn open_mode(cmd: Command) -> Option<OpenMode> {
    match spec(cmd).lister {
        Some(Lister::Open(mode)) => Some(mode),
        _ => None,
    }
}

pub(super) fn replace_kind(cmd: Command) -> Option<ReplaceKind> {
    spec(cmd).replace
}

pub(super) fn close_confirm(cmd: Command) -> Option<CloseConfirm> {
    spec(cmd).close_confirm
}

pub(super) fn location(cmd: Command) -> Option<LocationSpec> {
    spec(cmd).location
}

pub(super) fn theme_action(cmd: Command) -> Option<ThemeAction> {
    spec(cmd).theme
}

pub(super) fn boundary_seek(cmd: Command) -> Option<BoundarySeek> {
    spec(cmd).boundary
}

pub(super) fn boundary_delete(cmd: Command) -> Option<BoundaryDelete> {
    spec(cmd).boundary_delete
}

pub(super) fn blank_line_seek(cmd: Command) -> Option<BlankLineSeek> {
    spec(cmd).blank_line
}

pub(super) fn line_edit(cmd: Command) -> Option<LineEdit> {
    spec(cmd).line_edit
}

pub(super) fn write_code(cmd: Command) -> Option<WriteCode> {
    spec(cmd).write_code
}

pub(super) fn scope(cmd: Command) -> Option<ScopeAction> {
    spec(cmd).scope
}

pub(super) fn indent_mode(cmd: Command) -> Option<IndentMode> {
    spec(cmd).indent
}

pub(super) fn vertical_move(cmd: Command) -> Option<VerticalMove> {
    spec(cmd).vertical
}

pub(super) fn jump_move(cmd: Command) -> Option<JumpMove> {
    spec(cmd).jump
}

pub(super) fn clipboard_role(cmd: Command) -> Option<ClipboardRole> {
    spec(cmd).clipboard
}

pub(super) fn clipboard_prompt(cmd: Command) -> Option<ClipboardPrompt> {
    match clipboard_role(cmd) {
        Some(ClipboardRole::Collect) => Some(ClipboardPrompt::Collect),
        Some(ClipboardRole::MultiInteractive) => Some(ClipboardPrompt::Interactive),
        _ => None,
    }
}

pub(super) fn selection_need(cmd: Command) -> SelectionNeed {
    spec(cmd).selection
}

pub(super) fn extends_paste(cmd: Command) -> bool {
    match clipboard_role(cmd) {
        Some(ClipboardRole::Paste(intent)) => intent.kind != PasteKind::New,
        _ => false,
    }
}

pub(super) fn notepad_keeps_mark(cmd: Command) -> bool {
    spec(cmd).notepad_keeps_mark
}

pub(super) fn agent_focus_allowed(cmd: Command) -> bool {
    spec(cmd).agent_focus_allowed
}

pub(super) fn requires_manual_input(cmd: Command) -> bool {
    spec(cmd).manual_input
}

pub(super) fn is_macro_command(cmd: Command) -> bool {
    spec(cmd).macro_command
}

pub(super) fn file_identity_query(cmd: Command) -> bool {
    spec(cmd).file_identity_query
}

pub(super) fn keeps_completion(cmd: Command) -> bool {
    spec(cmd).keeps_completion
}

/// The label in front of the input field of a query bar.
pub(super) fn prompt_label(cmd: Command, shell_output: bool) -> &'static str {
    match cmd {
        Exit5ed => "Unsaved changes. Type yes to discard all",
        SetFaceSize => "Font size (6–128)",
        SetFaceSizeThisBuffer => "Buffer font size (6–128)",
        RenameFileQuery => "Rename to",
        MakeDirectoryQuery => "Make directory",
        SaveToQuery => "Save as new file",
        ListAllLocationsOfTypeDefinition => "Find type",
        ListAllLocations
        | ListAllLocationsCaseInsensitive
        | ListAllSubstringLocations
        | ListAllSubstringLocationsCaseInsensitive => "Search open buffers",
        ExecuteAnyCli if shell_output => "Shell command",
        ExecuteAnyCli => "Output buffer",
        Search => "Search",
        ReverseSearch => "Search backwards",
        GotoLine => "Go to line",
        MultiPasteInteractiveQuick => "How many slots to paste",
        _ => "Open file",
    }
}
