//! Holds the printers and tells the views when they change.

use std::cell::RefCell;
use std::rc::Rc;

use crate::printer::Printers;

type Listener = Box<dyn Fn(&Printers)>;

/// A shared handle on the state. Cloning it does not copy the state.
///
/// Listeners must hold their widgets weakly: widgets keep the store alive
/// through their callbacks, so a strong reference back would never be freed.
#[derive(Clone, Default)]
pub(super) struct Store(Rc<Inner>);

#[derive(Default)]
struct Inner {
    state: RefCell<Printers>,
    listeners: RefCell<Vec<Listener>>,
}

impl Store {
    /// Call `listener` now, and again after every change.
    pub(super) fn subscribe(&self, listener: impl Fn(&Printers) + 'static) {
        listener(&self.snapshot());
        self.0.listeners.borrow_mut().push(Box::new(listener));
    }

    pub(super) fn update<T>(&self, change: impl FnOnce(&mut Printers) -> T) -> T {
        let result = change(&mut self.0.state.borrow_mut());
        let snapshot = self.snapshot();
        for listener in self.0.listeners.borrow().iter() {
            listener(&snapshot);
        }
        result
    }

    /// A copy, so that no borrow is held while a listener runs: a widget signal
    /// fired by a listener may well update the state again.
    pub(super) fn snapshot(&self) -> Printers {
        self.0.state.borrow().clone()
    }
}
