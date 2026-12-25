//! 本地模型跑在 CPU 上。含章与知意共用。

use candle_core::Device;

use crate::NeuralError;

pub(crate) fn default_device() -> Result<Device, NeuralError> {
    Ok(Device::Cpu)
}
