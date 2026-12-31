use std::rc::Rc;

use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl,
};
use windows::core::{Ref, Result, implement};

use super::Shared;

/// 应用强行结束我们的组句（如点到别处，或富文本编辑器在网址节点边界秒杀行内组句）时框架回调。
/// 若判为宿主秒杀行内组句，保留候选窗与 Server 缓冲并降级为纯候选窗模式；否则清本地状态、记下 Server 缓冲要清。
#[implement(ITfCompositionSink)]
pub(super) struct CompositionSink {
    shared: Rc<Shared>,
}

impl CompositionSink {
    pub(super) fn new(shared: Rc<Shared>) -> Self {
        Self { shared }
    }
}

impl ITfCompositionSink_Impl for CompositionSink_Impl {
    fn OnCompositionTerminated(
        &self,
        ecwrite: u32,
        composition: Ref<ITfComposition>,
    ) -> Result<()> {
        self.shared.on_composition_terminated(ecwrite, composition);
        Ok(())
    }
}
