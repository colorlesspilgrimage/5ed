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

const NOTEPAD_KEEPS_MARK: u16 = 1 << 0;
const AGENT_FOCUS_ALLOWED: u16 = 1 << 1;
const PROMPT_MANUAL_INPUT: u16 = 1 << 2;
const MACRO_COMMAND: u16 = 1 << 3;
const FILE_IDENTITY_QUERY: u16 = 1 << 4;
const KEEPS_COMPLETION: u16 = 1 << 5;
const SELECTION_ALWAYS: u16 = 1 << 6;
const SELECTION_IF_NOT_CHAINED: u16 = 1 << 7;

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
    pub flags: u16,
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
        flags: 0,
    };
}

macro_rules! spec {
    (flags = $flags:expr $(, $field:ident : $value:expr)* $(,)?) => {
        CommandSpec { flags: $flags, $($field: Some($value),)* ..CommandSpec::NONE }
    };
    ($($field:ident : $value:expr),* $(,)?) => {
        CommandSpec { $($field: Some($value),)* ..CommandSpec::NONE }
    };
}

/// The one table of what each command means. The match is exhaustive over
/// every generated `Command` variant so a new command must be classified here.
pub(super) fn spec(cmd: Command) -> CommandSpec {
    match cmd {
        AgentOpen => spec! { lister: Lister::Agent },
        AgentPaste => spec! { flags = SELECTION_ALWAYS },
        AutoIndentLineAtCursor => spec! { indent: IndentMode::Line },
        AutoIndentRange => spec! { indent: IndentMode::Range },
        AutoIndentWholeFile => spec! { indent: IndentMode::WholeFile },
        BackspaceAlphaNumericBoundary => {
            spec! { boundary: BoundarySeek { right: false, kind: BoundaryKind::AlphaNumeric, camel: false }, boundary_delete: BoundaryDelete::Between }
        }
        BeginClipboardCollectionMode => spec! { clipboard: ClipboardRole::Collect },
        BuildInBuildPanel => spec! { flags = AGENT_FOCUS_ALLOWED },
        ChangeActivePanel => spec! { flags = AGENT_FOCUS_ALLOWED },
        ChangeActivePanelBackwards => spec! { flags = AGENT_FOCUS_ALLOWED },
        CleanAllLines => spec! { line_edit: LineEdit::Clean { all_lines: true } },
        CleanTrailingWhitespace => spec! { line_edit: LineEdit::Clean { all_lines: false } },
        ClearAllThemes => spec! { theme: ThemeAction::Clear },
        ClearClipboard => spec! { clipboard: ClipboardRole::Clear },
        ClipboardRecordClip => spec! { flags = SELECTION_ALWAYS },
        ClosePanel => spec! { flags = AGENT_FOCUS_ALLOWED },
        CommandLister => spec! { flags = AGENT_FOCUS_ALLOWED, lister: Lister::Command },
        CommentLine => spec! { line_edit: LineEdit::Comment { action: CommentAction::Add } },
        CommentLineToggle => {
            spec! { line_edit: LineEdit::Comment { action: CommentAction::Toggle } }
        }
        DeleteAlphaNumericBoundary => {
            spec! { boundary: BoundarySeek { right: true, kind: BoundaryKind::AlphaNumeric, camel: false }, boundary_delete: BoundaryDelete::Between }
        }
        DeleteCurrentScope => spec! { scope: ScopeAction::Delete },
        DeleteFileQuery => {
            spec! { flags = PROMPT_MANUAL_INPUT | FILE_IDENTITY_QUERY, close_confirm: CloseConfirm::Delete }
        }
        DeleteLine => spec! { line_edit: LineEdit::Delete },
        DuplicateLine => spec! { line_edit: LineEdit::Duplicate },
        Exit5ed => spec! { flags = AGENT_FOCUS_ALLOWED | PROMPT_MANUAL_INPUT },
        GitOpen => spec! { flags = AGENT_FOCUS_ALLOWED },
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
        InteractiveSwitchBuffer => {
            spec! { flags = AGENT_FOCUS_ALLOWED, lister: Lister::Buffers(BufferLister::Switch) }
        }
        JumpToDefinition => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Input, definition: true, defs: true, picker: true, ..LocationSpec::NONE } }
        }
        KeyboardMacroFinishRecording => spec! { flags = MACRO_COMMAND },
        KeyboardMacroReplay => spec! { flags = NOTEPAD_KEEPS_MARK | MACRO_COMMAND },
        KeyboardMacroStartRecording => spec! { flags = MACRO_COMMAND },
        KillBuffer => spec! { flags = PROMPT_MANUAL_INPUT, close_confirm: CloseConfirm::Discard },
        ListAllFunctionsAllBuffers => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Input, functions: true, defs: true, ..LocationSpec::NONE } }
        }
        ListAllFunctionsAllBuffersLister => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Input, functions: true, defs: true, picker: true, ..LocationSpec::NONE } }
        }
        ListAllFunctionsCurrentBuffer => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Input, functions: true, local: true, defs: true, ..LocationSpec::NONE } }
        }
        ListAllFunctionsCurrentBufferLister => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Input, functions: true, local: true, defs: true, picker: true, ..LocationSpec::NONE } }
        }
        ListAllLocations => {
            spec! { location: LocationSpec { prompt: true, query: LocationQuery::Input, ..LocationSpec::NONE } }
        }
        ListAllLocationsCaseInsensitive => {
            spec! { location: LocationSpec { prompt: true, query: LocationQuery::Input, folded: true, ..LocationSpec::NONE } }
        }
        ListAllLocationsOfIdentifier => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Identifier, ..LocationSpec::NONE } }
        }
        ListAllLocationsOfIdentifierCaseInsensitive => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Identifier, folded: true, ..LocationSpec::NONE } }
        }
        ListAllLocationsOfSelection => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Selection, ..LocationSpec::NONE } }
        }
        ListAllLocationsOfSelectionCaseInsensitive => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Selection, folded: true, ..LocationSpec::NONE } }
        }
        ListAllLocationsOfTypeDefinition => {
            spec! { location: LocationSpec { prompt: true, query: LocationQuery::Input, types: true, ..LocationSpec::NONE } }
        }
        ListAllLocationsOfTypeDefinitionOfIdentifier => {
            spec! { location: LocationSpec { prompt: false, query: LocationQuery::Identifier, types: true, ..LocationSpec::NONE } }
        }
        ListAllSubstringLocations => {
            spec! { location: LocationSpec { prompt: true, query: LocationQuery::Input, substring: true, ..LocationSpec::NONE } }
        }
        ListAllSubstringLocationsCaseInsensitive => {
            spec! { location: LocationSpec { prompt: true, query: LocationQuery::Input, substring: true, folded: true, ..LocationSpec::NONE } }
        }
        LoadThemeCurrentBuffer => spec! { theme: ThemeAction::CurrentBuffer },
        LoadThemesDefaultFolder => spec! { theme: ThemeAction::DefaultFolder },
        LoadThemesHotDirectory => spec! { theme: ThemeAction::HotDirectory },
        MoveDown => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Line } },
        MoveDown10 => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Ten } },
        MoveDownTextual => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Line } },
        MoveDownToBlankLine => {
            spec! { blank_line: BlankLineSeek { forward: true, target: BlankTarget::LineStart } }
        }
        MoveDownToBlankLineEnd => {
            spec! { blank_line: BlankLineSeek { forward: true, target: BlankTarget::LineEnd } }
        }
        MoveDownToBlankLineSkipWhitespace => {
            spec! { blank_line: BlankLineSeek { forward: true, target: BlankTarget::Leading } }
        }
        MoveLeftAlphaNumericBoundary => {
            spec! { boundary: BoundarySeek { right: false, kind: BoundaryKind::AlphaNumeric, camel: false } }
        }
        MoveLeftAlphaNumericOrCamelBoundary => {
            spec! { boundary: BoundarySeek { right: false, kind: BoundaryKind::AlphaNumericOrCamel, camel: true } }
        }
        MoveLeftTokenBoundary => {
            spec! { boundary: BoundarySeek { right: false, kind: BoundaryKind::Token, camel: false } }
        }
        MoveLeftWhitespaceBoundary => {
            spec! { boundary: BoundarySeek { right: false, kind: BoundaryKind::Whitespace, camel: false } }
        }
        MoveLeftWhitespaceOrTokenBoundary => {
            spec! { boundary: BoundarySeek { right: false, kind: BoundaryKind::WhitespaceOrToken, camel: false } }
        }
        MoveLineDown => spec! { line_edit: LineEdit::Move { up: false } },
        MoveLineUp => spec! { line_edit: LineEdit::Move { up: true } },
        MoveRightAlphaNumericBoundary => {
            spec! { boundary: BoundarySeek { right: true, kind: BoundaryKind::AlphaNumeric, camel: false } }
        }
        MoveRightAlphaNumericOrCamelBoundary => {
            spec! { boundary: BoundarySeek { right: true, kind: BoundaryKind::AlphaNumericOrCamel, camel: true } }
        }
        MoveRightTokenBoundary => {
            spec! { boundary: BoundarySeek { right: true, kind: BoundaryKind::Token, camel: false } }
        }
        MoveRightWhitespaceBoundary => {
            spec! { boundary: BoundarySeek { right: true, kind: BoundaryKind::Whitespace, camel: false } }
        }
        MoveRightWhitespaceOrTokenBoundary => {
            spec! { boundary: BoundarySeek { right: true, kind: BoundaryKind::WhitespaceOrToken, camel: false } }
        }
        MoveUp => spec! { vertical: VerticalMove { up: true, step: VerticalStep::Line } },
        MoveUp10 => spec! { vertical: VerticalMove { up: true, step: VerticalStep::Ten } },
        MoveUpToBlankLine => {
            spec! { blank_line: BlankLineSeek { forward: false, target: BlankTarget::LineStart } }
        }
        MoveUpToBlankLineEnd => {
            spec! { blank_line: BlankLineSeek { forward: false, target: BlankTarget::LineEnd } }
        }
        MoveUpToBlankLineSkipWhitespace => {
            spec! { blank_line: BlankLineSeek { forward: false, target: BlankTarget::Leading } }
        }
        MultiPaste => {
            spec! { flags = SELECTION_IF_NOT_CHAINED, clipboard: ClipboardRole::Paste(PasteIntent { kind: PasteKind::Multi, indents: false }) }
        }
        MultiPasteInteractive => spec! { clipboard: ClipboardRole::MultiInteractive },
        MultiPasteInteractiveQuick => spec! { clipboard: ClipboardRole::MultiInteractiveQuick },
        OpenInOther => spec! { flags = AGENT_FOCUS_ALLOWED, lister: Lister::Open(OpenMode::Other) },
        OpenLongBraces => spec! { write_code: WriteCode::OpenBraces { close: b"}" } },
        OpenLongBracesBreak => spec! { write_code: WriteCode::OpenBraces { close: b"}break;" } },
        OpenLongBracesSemicolon => spec! { write_code: WriteCode::OpenBraces { close: b"};" } },
        PageDown => spec! { vertical: VerticalMove { up: false, step: VerticalStep::Page } },
        PageUp => spec! { vertical: VerticalMove { up: true, step: VerticalStep::Page } },
        Paste => {
            spec! { flags = SELECTION_ALWAYS, clipboard: ClipboardRole::Paste(PasteIntent { kind: PasteKind::New, indents: false }) }
        }
        PasteAndIndent => {
            spec! { flags = SELECTION_ALWAYS, clipboard: ClipboardRole::Paste(PasteIntent { kind: PasteKind::New, indents: true }) }
        }
        PasteNext => {
            spec! { flags = SELECTION_ALWAYS, clipboard: ClipboardRole::Paste(PasteIntent { kind: PasteKind::Next, indents: false }) }
        }
        PasteNextAndIndent => {
            spec! { flags = SELECTION_ALWAYS, clipboard: ClipboardRole::Paste(PasteIntent { kind: PasteKind::Next, indents: true }) }
        }
        PlaceInScope => spec! { write_code: WriteCode::Enclose { open: b"{", close: b"}" } },
        ProjectCommandLister => {
            spec! { flags = AGENT_FOCUS_ALLOWED, lister: Lister::ProjectCommand }
        }
        ProjectFkeyCommand => spec! { flags = PROMPT_MANUAL_INPUT },
        QueryReplace => spec! { replace: ReplaceKind::ToEnd },
        QueryReplaceIdentifier => spec! { replace: ReplaceKind::Identifier },
        QueryReplaceSelection => spec! { replace: ReplaceKind::Selection },
        QuickSwapBuffer => spec! { flags = AGENT_FOCUS_ALLOWED },
        RenameFileQuery => spec! { flags = PROMPT_MANUAL_INPUT | FILE_IDENTITY_QUERY },
        ReplaceInAllBuffers => spec! { replace: ReplaceKind::AllBuffers },
        ReplaceInBuffer => spec! { replace: ReplaceKind::Buffer },
        ReplaceInRange => spec! { replace: ReplaceKind::Range },
        SelectAll => spec! { flags = NOTEPAD_KEEPS_MARK },
        SelectNextScopeAbsolute => {
            spec! { flags = NOTEPAD_KEEPS_MARK, scope: ScopeAction::Select(ScopeSelect::NextAbsolute) }
        }
        SelectNextScopeAfterCurrent => {
            spec! { flags = NOTEPAD_KEEPS_MARK, scope: ScopeAction::Select(ScopeSelect::NextAfterCurrent) }
        }
        SelectPrevScopeAbsolute => {
            spec! { flags = NOTEPAD_KEEPS_MARK, scope: ScopeAction::Select(ScopeSelect::PrevAbsolute) }
        }
        SelectPrevTopMostScope => {
            spec! { flags = NOTEPAD_KEEPS_MARK, scope: ScopeAction::Select(ScopeSelect::PrevTopMost) }
        }
        SelectSurroundingScope => {
            spec! { flags = NOTEPAD_KEEPS_MARK, scope: ScopeAction::Select(ScopeSelect::Surrounding) }
        }
        SelectSurroundingScopeMaximal => {
            spec! { flags = NOTEPAD_KEEPS_MARK, scope: ScopeAction::Select(ScopeSelect::SurroundingMaximal) }
        }
        SnipeBackwardWhitespaceOrTokenBoundary => {
            spec! { boundary: BoundarySeek { right: false, kind: BoundaryKind::WhitespaceOrToken, camel: false }, boundary_delete: BoundaryDelete::SnipeBackward }
        }
        SnipeForwardWhitespaceOrTokenBoundary => {
            spec! { boundary: BoundarySeek { right: true, kind: BoundaryKind::WhitespaceOrToken, camel: false }, boundary_delete: BoundaryDelete::SnipeForward }
        }
        SnippetLister => {
            spec! { flags = NOTEPAD_KEEPS_MARK, lister: Lister::Choices(ChoiceLister::Snippet) }
        }
        SwapPanels => spec! { flags = AGENT_FOCUS_ALLOWED },
        ThemeLister => spec! { lister: Lister::Themes, theme: ThemeAction::Lister },
        UncommentLine => spec! { line_edit: LineEdit::Comment { action: CommentAction::Remove } },
        ViewJumpListWithLister => spec! { lister: Lister::Choices(ChoiceLister::Jump) },
        WordComplete => spec! { flags = KEEPS_COMPLETION },
        WordCompleteDropDown => {
            spec! { flags = KEEPS_COMPLETION, lister: Lister::Choices(ChoiceLister::Complete) }
        }
        WriteBlock => spec! { write_code: WriteCode::Enclose { open: b"/* ", close: b" */" } },
        WriteHack => spec! { write_code: WriteCode::Tag(WriteTag::Hack) },
        WriteNote => spec! { write_code: WriteCode::Tag(WriteTag::Note) },
        WriteSpace => spec! { write_code: WriteCode::Insert(b" ") },
        WriteTodo => spec! { write_code: WriteCode::Tag(WriteTag::Todo) },
        WriteUnderscore => spec! { write_code: WriteCode::Insert(b"_") },
        WriteZeroStruct => spec! { write_code: WriteCode::Insert(b" = {};") },
        AgentClose
        | AgentCopyScreen
        | AgentFollowToggle
        | AgentOpen1
        | AgentOpen2
        | AgentOpen3
        | AgentOpen4
        | AgentScrollPageDown
        | AgentScrollPageUp
        | AllowMouse
        | BackspaceChar
        | BasicChangeActivePanel
        | BuildSearch
        | CenterView
        | ChangeToBuildPanel
        | ClickSetCursor
        | ClickSetCursorAndMark
        | ClickSetCursorIfLbutton
        | ClickSetMark
        | CloseAllCode
        | CloseBuildPanel
        | Copy
        | CursorMarkSwap
        | Cut
        | DecreaseFaceSize
        | DefaultFileExternallyModified
        | DefaultStartup
        | DefaultTryExit
        | DefaultViewInputHandler
        | DeleteChar
        | DeleteRange
        | ExecuteAnyCli
        | ExecutePreviousCli
        | GoToUserDirectory
        | GotoBeginningOfFile
        | GotoEndOfFile
        | GotoJumpAtCursor
        | GotoJumpAtCursorSamePanel
        | GotoLine
        | HideFilebar
        | HideScrollbar
        | IfReadOnlyGotoPosition
        | IfReadOnlyGotoPositionSamePanel
        | IncreaseFaceSize
        | JumpToDefinitionAtCursor
        | JumpToLastPoint
        | LeftAdjustView
        | LoadProject
        | MakeDirectoryQuery
        | MouseWheelChangeFaceSize
        | MouseWheelScroll
        | MoveLeft
        | MoveRight
        | OpenAllCode
        | OpenAllCodeRecursive
        | OpenFileInQuotes
        | OpenMatchingFileCpp
        | OpenPanelHsplit
        | OpenPanelVsplit
        | ProjectCommandF1
        | ProjectCommandF10
        | ProjectCommandF11
        | ProjectCommandF12
        | ProjectCommandF13
        | ProjectCommandF14
        | ProjectCommandF15
        | ProjectCommandF16
        | ProjectCommandF2
        | ProjectCommandF3
        | ProjectCommandF4
        | ProjectCommandF5
        | ProjectCommandF6
        | ProjectCommandF7
        | ProjectCommandF8
        | ProjectCommandF9
        | ProjectGoToRootDirectory
        | ProjectReprint
        | Redo
        | RedoAllBuffers
        | ReloadFromDisk
        | Reopen
        | ReverseSearch
        | ReverseSearchIdentifier
        | Save
        | SaveAllDirtyBuffers
        | SaveToQuery
        | Search
        | SearchIdentifier
        | SeekBeginningOfLine
        | SeekBeginningOfTextualLine
        | SeekEndOfLine
        | SeekEndOfTextualLine
        | SetEolModeFromContents
        | SetEolModeToBinary
        | SetEolModeToCrlf
        | SetEolModeToLf
        | SetFaceSize
        | SetFaceSizeThisBuffer
        | SetMark
        | SetModeToNotepadLike
        | SetModeToOriginal
        | ShowFilebar
        | ShowScrollbar
        | SuppressMouse
        | ToLowercase
        | ToUppercase
        | ToggleFilebar
        | ToggleFpsMeter
        | ToggleFullscreen
        | ToggleHighlightEnclosingScopes
        | ToggleHighlightLineAtCursor
        | ToggleLineNumbers
        | ToggleLineWrap
        | ToggleMouse
        | ToggleParenMatchingHelper
        | ToggleShowWhitespace
        | ToggleVirtualWhitespace
        | Undo
        | UndoAllBuffers
        | ViewBufferOtherPanel
        | WriteTextAndAutoIndent
        | WriteTextInput => CommandSpec::NONE,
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
    let flags = spec(cmd).flags;
    if flags & SELECTION_ALWAYS != 0 {
        SelectionNeed::Always
    } else if flags & SELECTION_IF_NOT_CHAINED != 0 {
        SelectionNeed::IfNotChained
    } else {
        SelectionNeed::Never
    }
}

pub(super) fn extends_paste(cmd: Command) -> bool {
    match clipboard_role(cmd) {
        Some(ClipboardRole::Paste(intent)) => intent.kind != PasteKind::New,
        _ => false,
    }
}

pub(super) fn notepad_keeps_mark(cmd: Command) -> bool {
    spec(cmd).flags & NOTEPAD_KEEPS_MARK != 0
}

pub(super) fn agent_focus_allowed(cmd: Command) -> bool {
    spec(cmd).flags & AGENT_FOCUS_ALLOWED != 0
}

pub(super) fn requires_manual_input(cmd: Command) -> bool {
    spec(cmd).flags & PROMPT_MANUAL_INPUT != 0
}

pub(super) fn is_macro_command(cmd: Command) -> bool {
    spec(cmd).flags & MACRO_COMMAND != 0
}

pub(super) fn file_identity_query(cmd: Command) -> bool {
    spec(cmd).flags & FILE_IDENTITY_QUERY != 0
}

pub(super) fn keeps_completion(cmd: Command) -> bool {
    spec(cmd).flags & KEEPS_COMPLETION != 0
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

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = Command> {
        COMMANDS.iter().map(|entry| entry.id)
    }

    #[test]
    fn taxonomy_inventory_is_stable() {
        assert_eq!(all().filter(|&cmd| lister(cmd).is_some()).count(), 13);
        assert_eq!(all().filter(|&cmd| replace_kind(cmd).is_some()).count(), 6);
        assert_eq!(all().filter(|&cmd| close_confirm(cmd).is_some()).count(), 2);
        assert_eq!(all().filter(|&cmd| location(cmd).is_some()).count(), 15);
        assert_eq!(all().filter(|&cmd| theme_action(cmd).is_some()).count(), 5);
        assert_eq!(
            all().filter(|&cmd| boundary_seek(cmd).is_some()).count(),
            14
        );
        assert_eq!(
            all().filter(|&cmd| boundary_delete(cmd).is_some()).count(),
            4
        );
        assert_eq!(
            all().filter(|&cmd| blank_line_seek(cmd).is_some()).count(),
            6
        );
        assert_eq!(all().filter(|&cmd| line_edit(cmd).is_some()).count(), 9);
        assert_eq!(all().filter(|&cmd| write_code(cmd).is_some()).count(), 12);
        assert_eq!(all().filter(|&cmd| scope(cmd).is_some()).count(), 7);
        assert_eq!(all().filter(|&cmd| indent_mode(cmd).is_some()).count(), 3);
        assert_eq!(all().filter(|&cmd| vertical_move(cmd).is_some()).count(), 7);
        assert_eq!(all().filter(|&cmd| jump_move(cmd).is_some()).count(), 6);
        assert_eq!(
            all().filter(|&cmd| clipboard_role(cmd).is_some()).count(),
            9
        );
        assert_eq!(all().filter(|&cmd| notepad_keeps_mark(cmd)).count(), 9);
        assert_eq!(all().filter(|&cmd| agent_focus_allowed(cmd)).count(), 12);
        assert_eq!(all().filter(|&cmd| requires_manual_input(cmd)).count(), 5);
        assert_eq!(all().filter(|&cmd| is_macro_command(cmd)).count(), 3);
        assert_eq!(all().filter(|&cmd| file_identity_query(cmd)).count(), 2);
        assert_eq!(all().filter(|&cmd| keeps_completion(cmd)).count(), 2);
        assert_eq!(
            all()
                .filter(|&cmd| selection_need(cmd) != SelectionNeed::Never)
                .count(),
            7
        );
    }

    #[test]
    fn typed_intents_preserve_the_old_classifications() {
        assert_eq!(open_mode(InteractiveOpen), Some(OpenMode::Open));
        assert_eq!(open_mode(InteractiveNew), Some(OpenMode::New));
        assert_eq!(open_mode(Search), None);
        assert!(matches!(
            lister(SnippetLister),
            Some(Lister::Choices(ChoiceLister::Snippet))
        ));
        assert_eq!(replace_kind(ReplaceInRange), Some(ReplaceKind::Range));
        assert_eq!(close_confirm(DeleteFileQuery), Some(CloseConfirm::Delete));
        assert_eq!(close_confirm(KillBuffer), Some(CloseConfirm::Discard));
        assert!(requires_manual_input(DeleteFileQuery));
        assert!(!requires_manual_input(Search));
        assert!(agent_focus_allowed(CommandLister));
        assert!(!agent_focus_allowed(Paste));
        assert!(notepad_keeps_mark(SnippetLister));
        assert!(!notepad_keeps_mark(CommandLister));
        assert_eq!(selection_need(PasteNext), SelectionNeed::Always);
        assert_eq!(selection_need(MultiPaste), SelectionNeed::IfNotChained);
        assert_eq!(selection_need(Copy), SelectionNeed::Never);
        assert!(extends_paste(PasteNext));
        assert!(!extends_paste(Paste));
        assert_eq!(
            boundary_seek(MoveRightAlphaNumericOrCamelBoundary),
            Some(BoundarySeek {
                right: true,
                kind: BoundaryKind::AlphaNumericOrCamel,
                camel: true,
            })
        );
        assert_eq!(
            boundary_seek(BackspaceAlphaNumericBoundary),
            Some(BoundarySeek {
                right: false,
                kind: BoundaryKind::AlphaNumeric,
                camel: false,
            })
        );
        assert_eq!(
            boundary_delete(SnipeBackwardWhitespaceOrTokenBoundary),
            Some(BoundaryDelete::SnipeBackward)
        );
        assert_eq!(
            boundary_delete(DeleteAlphaNumericBoundary),
            Some(BoundaryDelete::Between)
        );
        assert_eq!(
            blank_line_seek(MoveUpToBlankLineSkipWhitespace),
            Some(BlankLineSeek {
                forward: false,
                target: BlankTarget::Leading
            })
        );
        assert_eq!(
            blank_line_seek(MoveDownToBlankLineEnd),
            Some(BlankLineSeek {
                forward: true,
                target: BlankTarget::LineEnd
            })
        );
        assert_eq!(vertical_move(PageUp).unwrap().rows(40), 40);
        assert_eq!(vertical_move(MoveUp10).unwrap().rows(40), 10);
        assert_eq!(vertical_move(MoveDown).unwrap().rows(40), 1);
        assert_eq!(jump_move(GotoPrevJumpNoSkips), Some(JumpMove::PrevAll));
        assert!(jump_move(GotoPrevJumpNoSkips).unwrap().previous());
        assert!(jump_move(GotoPrevJumpNoSkips).unwrap().include_sub());
        assert!(jump_move(GotoFirstJumpSamePanelSticky).unwrap().sticky());
        assert_eq!(prompt_label(Search, false), "Search");
        assert_eq!(prompt_label(ExecuteAnyCli, true), "Shell command");
        assert_eq!(prompt_label(ExecuteAnyCli, false), "Output buffer");
        let search = location(ListAllLocations).unwrap();
        assert!(search.prompt && !search.defs && !search.picker);
        let defs = location(JumpToDefinition).unwrap();
        assert!(defs.definition && defs.defs && defs.picker);
    }
}
