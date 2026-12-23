use std::{rc::Rc, sync::Arc};

use swc_next_plugin_runtime::compose::Prepared;

use crate::abi;

pub(crate) struct JsState {
    pub id: u32,
    _provider: Arc<Prepared>,
}

impl JsState {
    pub(crate) fn register(id: u32, provider: Arc<Prepared>) -> Rc<Self> {
        Rc::new(Self {
            id,
            _provider: provider,
        })
    }
}

impl Drop for JsState {
    fn drop(&mut self) {
        abi::drop_instance(self.id);
    }
}
