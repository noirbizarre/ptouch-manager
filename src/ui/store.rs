//! Holds a piece of state and tells the views when it changes.

use std::cell::RefCell;
use std::rc::Rc;

type Listener<T> = Box<dyn Fn(&T)>;

/// A shared handle on the state. Cloning it does not copy the state.
///
/// Listeners must hold their widgets weakly: widgets keep the store alive
/// through their callbacks, so a strong reference back would never be freed.
pub(super) struct Store<T>(Rc<Inner<T>>);

// Derived, these would ask `T` to be `Clone` and `Default` for no reason.
impl<T> Clone for Store<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T: Default> Default for Store<T> {
    fn default() -> Self {
        Self(Rc::new(Inner {
            state: RefCell::default(),
            listeners: RefCell::default(),
        }))
    }
}

struct Inner<T> {
    state: RefCell<T>,
    listeners: RefCell<Vec<Listener<T>>>,
}

impl<T: Clone> Store<T> {
    /// Call `listener` now, and again after every change.
    pub(super) fn subscribe(&self, listener: impl Fn(&T) + 'static) {
        listener(&self.snapshot());
        self.0.listeners.borrow_mut().push(Box::new(listener));
    }

    pub(super) fn update<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        let result = change(&mut self.0.state.borrow_mut());
        let snapshot = self.snapshot();
        for listener in self.0.listeners.borrow().iter() {
            listener(&snapshot);
        }
        result
    }

    /// A copy, so that no borrow is held while a listener runs: a widget signal
    /// fired by a listener may well update the state again.
    pub(super) fn snapshot(&self) -> T {
        self.0.state.borrow().clone()
    }
}
