//! 控件产出的消息：多数是「把配置文件里的某一项改成某个值」，其余是界面自己的状态与按钮动作。

mod field_id;
mod popup;
mod text_kind;
mod theme;

pub use field_id::FieldId;
pub use popup::Popup;
pub use text_kind::TextKind;
pub use theme::{Surface, ThemeMessage};

use bamboo_slip::{Edit, KeyPress, TableEvent};
use qingjian_download::Item;
use qingjian_learning::HabitKind;
use qingjian_platform::FontSlot;

use crate::library::Kind;
use crate::page_id::PageId;
use crate::shortcut::Shortcut;
use crate::system::action::Action;

#[derive(Debug, Clone)]
pub enum Message {
    Page(PageId),
    /// 工具栏的前后箭头：回到上一个看过的页、再走回来。
    Back,
    Forward,
    /// 原地改配置文件里的 `[分节] 键 = 值`。
    Set(&'static str, &'static str, toml_edit::Value),
    /// 同上，值是字符串数组。
    SetList(&'static str, &'static str, Vec<String>),
    /// 改当前形码方案的一条按键规则（`[code.<id>] 键 = 值`，id 是 `[general] code` 选的那套）。
    SetCodeRule(&'static str, bool),
    /// 改当前主题一处的自定义字体（`[<FontSlot::section>] <theme_id> = "<font>"`，空串为跟随）。
    SetThemeFont(FontSlot, String),
    OpenMenu(Popup),
    /// 关掉弹出菜单（点了菜单外面、按了 Esc）。
    CloseMenu,
    Size(TextKind, i32),
    /// 字重加减一档（100）。
    Weight(TextKind, i32),
    /// 字号与字重回到主题的。
    ResetSizes(TextKind),
    Run(Action),
    /// 输入框里的一次编辑（打字、挪光标、输入法组字）。
    Edit(FieldId, Edit),
    /// 回车或离开输入框：存进配置。
    Commit(FieldId),
    /// Esc：扔掉没存的改动。
    Cancel(FieldId),
    /// 开始录这个快捷键。
    Record(Shortcut),
    /// 录制中按下的键。
    Recorded(Shortcut, KeyPress),
    /// Esc 或点了别处：不录了。
    StopRecording,
    /// 快捷键页的「恢复默认」。
    ResetShortcuts,
    /// 打开短语编辑卡片：`None` 新增，`Some(i)` 改第 i 条。
    OpenPhrase(Option<usize>),
    SavePhrase,
    /// 卡片里的「删除」（第一下只是确认）。
    DeletePhrase,
    ClosePhrase,
    /// 短语弹窗里选择候选位置（`None` 表示 1）。
    SetPhrasePosition(Option<usize>),
    /// 短语弹窗里步进调整权重（`+1` / `-1`，范围 1–999）。
    StepPhraseWeight(i32),
    /// 短语表格事件。
    PhrasesTable(TableEvent),
    /// 批量删除短语的确认 / 取消，或行菜单单条直删。
    DeletePhrasesDirect(Vec<usize>),
    ConfirmDeletePhrases,
    CancelDeletePhrases,
    /// 选文件导入短语，与已有的合并。
    ImportPhrases,
    /// 把短语存成一个文件。
    ExportPhrases,
    /// 输入习惯表格事件、分类筛选、删除、导入导出与清空。
    LearnedTable(TableEvent),
    LearnedFilter(Option<HabitKind>),
    DeleteLearnedDirect(Vec<usize>),
    ConfirmDeleteLearned,
    CancelDeleteLearned,
    ImportLearned,
    ExportLearned,
    RequestClearLearned,
    ConfirmClearLearned,
    CancelClearLearned,
    /// 屏蔽词表格事件与行内编辑。
    BlockedTable(TableEvent),
    AddBlockedInline,
    EditBlockedInline(usize),
    CommitBlockedInline,
    CancelBlockedInline,
    DeleteBlockedDirect(Vec<usize>),

    /// 第几条屏蔽词改成只挡这个词（`true`）或含有就挡。
    SetBlockedExact(usize, bool),
    ConfirmDeleteBlocked,
    CancelDeleteBlocked,
    ImportBlocked,
    ExportBlocked,
    /// 当前数据表格页撤销一步（⌘Z / Ctrl+Z 或点状态行「撤销」）。
    Undo,
    /// 选文件导入 `.qjt` / `.zip` 主题包。
    ImportTheme,
    /// 在线主题的浏览、下载、移除。
    Theme(ThemeMessage),
    /// 选文件导入设置（短语、密钥、状态条位置不动）。
    ImportConfig,
    /// 把设置存成一个文件（不含短语、密钥与状态条位置）。
    ExportConfig,
    /// 选文件导入词库或码表。
    Import(Kind),
    /// 请求移除一本词库或码表：可重新下载的直接移除，自己导入的先弹确认框。
    RequestRemove(Kind, String),
    /// 确认移除弹窗里的移除 / 取消。
    ConfirmRemove,
    CancelRemove,
    /// 把「我的词库」里的一本导出成 TSV（文件名不含扩展名）。
    ExportDict(String),
    /// 勾掉或勾上 Windows 的系统 Ctrl + Space（改的是系统设置，不是配置文件）。
    SystemCtrlSpace(bool),
    /// 表达式、问字两个模式键之一换成这个字母（撞了就对调）。
    ModeKey(&'static str, char),
    CheckUpdate,
    /// 实验功能里下载这个模型（模型清单里的 id；失败后的「重试」也是它）。
    DownloadModel(String),
    /// 「实验功能」页手动刷新模型清单。
    FetchModelIndex,
    /// 「词库」页从词库仓库取可下载的词库清单（失败后的「重试」也是它）。
    FetchDictIndex,
    /// 「获取更多词库」下载清单里的这一本（id；更新与重试也是它）。
    DownloadDict(String),
    /// 点了作者名：交给系统打开这个主页（打开前再核一次地址）。
    OpenLink(String),
    /// 取消正在下的模型或词库。
    CancelDownload(Item),
    /// 删掉下好的模型（id；第一下只是确认）。
    RemoveModel(String),
    /// 实验功能里开一个模型（id；`None` 是关掉，不用模型）。
    UseModel(Option<String>),
    /// 展开 / 收起 Windows 的一张展开卡片（从属项收在里面）。
    Expand(bamboo_slip::Key),
    /// 展开 / 收起「关于」页的数据来源。
    ToggleSources,
    /// 选一个程序，从它复制的内容不进剪贴板历史。
    ExcludeClipboardApp,
    /// 搜索框里打字。
    Search(Edit),
    /// 搜索框里回车：跳到 ↑ ↓ 选到的那条，没选过跳第一条。
    SearchCommit,
    /// 搜索框里按 ↑ ↓（`true` 是往下）。
    SearchStep(bool),
    /// 搜索框里 Esc：清空，回到导航。
    ClearSearch,
    /// 点了第几条搜索结果。
    Jump(usize),
    /// 点了 ⓘ、「了解更多」或页面的帮助：打开这个网址（官网文档的一段）。
    OpenDoc(String),
    Quit,
}

impl Message {
    pub fn set(
        section: &'static str,
        key: &'static str,
        value: impl Into<toml_edit::Value>,
    ) -> Self {
        Self::Set(section, key, value.into())
    }
}
