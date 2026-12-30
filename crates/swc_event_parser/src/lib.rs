//! Callback control flow shared by SWC's event parsers.
//!
//! Use the language crate's `events` adapter for a closure or implement its
//! `Sink` trait for a stateful consumer. Both paths return the same [`Response`]
//! type from `parse`. Syntax diagnostics arrive through the language's event
//! stream. The consumer decides whether to stop.

#![forbid(unsafe_code)]
#![no_std]

use core::{convert::Infallible, ops::ControlFlow};

/// How a consumer continues or stops a synchronous parse.
///
/// | Callback result | On completion | On early exit |
/// | --- | --- | --- |
/// | `()` | `()` | Always continues |
/// | [`ControlFlow<B>`](ControlFlow) | `Continue(())` | `Break(value)` |
/// | [`Result<(), E>`](Result) | `Ok(())` | `Err(error)` |
///
/// The first early exit ends all callbacks, including closing events for open
/// regions. A consumer that stops early may therefore hold a partial tree.
pub trait Response: private::Sealed + Sized {
    /// The value returned on early termination. Uninhabited for `()`.
    type Break;

    /// Continue parsing without stopping.
    const CONTINUE: Self;

    /// Normalize a callback response so the parser can propagate stops with `?`.
    fn into_result(self) -> Result<(), Self::Break>;

    /// Restore the consumer's return type when parsing ends.
    fn from_result(result: Result<(), Self::Break>) -> Self;
}

mod private {
    pub trait Sealed {}

    impl Sealed for () {}
    impl<B> Sealed for core::ops::ControlFlow<B> {}
    impl<E> Sealed for Result<(), E> {}
}

impl Response for () {
    type Break = Infallible;
    const CONTINUE: Self = ();

    #[inline]
    fn into_result(self) -> Result<(), Infallible> {
        Ok(())
    }

    #[inline]
    fn from_result(result: Result<(), Infallible>) {
        let Ok(()) = result;
    }
}

impl<B> Response for ControlFlow<B> {
    type Break = B;
    const CONTINUE: Self = Self::Continue(());

    #[inline]
    fn into_result(self) -> Result<(), B> {
        match self {
            Self::Continue(()) => Ok(()),
            Self::Break(value) => Err(value),
        }
    }

    #[inline]
    fn from_result(result: Result<(), B>) -> Self {
        match result {
            Ok(()) => Self::Continue(()),
            Err(value) => Self::Break(value),
        }
    }
}

impl<E> Response for Result<(), E> {
    type Break = E;
    const CONTINUE: Self = Ok(());

    #[inline]
    fn into_result(self) -> Self {
        self
    }

    #[inline]
    fn from_result(result: Self) -> Self {
        result
    }
}

/// Define a source-ordered `Sink` and `events` adapter for a parser with a
/// single event callback. Parsers with more hooks define their own sink and
/// use [`define_events!`] directly.
#[macro_export]
macro_rules! define_sink {
    ($event:ty) => {
        /// Receives events synchronously in source order.
        ///
        /// Pass `&mut sink` to `parse` to inspect its state afterwards. Use
        /// [`events`] for a closure. The default [`Response`] consumes all events.
        pub trait Sink<R: $crate::Response = ()> {
            /// Return a [`Response`] to continue or end the stream at this event.
            fn event(&mut self, event: $event) -> R;
        }

        impl<R: $crate::Response, S: Sink<R> + ?Sized> Sink<R> for &mut S {
            #[inline(always)]
            fn event(&mut self, event: $event) -> R {
                (**self).event(event)
            }
        }

        $crate::define_events!(Sink, $event);

        // Keep the consumer visible to the optimizer at each event site.
        // Formatters can discard cases for event kinds that cannot occur there.
        #[inline]
        fn emitter<R: $crate::Response>(
            mut sink: impl Sink<R>,
        ) -> impl FnMut($event) -> Result<(), R::Break> {
            #[inline(always)]
            move |event| sink.event(event).into_result()
        }
    };
}

/// Define a closure adapter for a language-specific sink. Binding the event
/// type here lets callers access event fields without annotating the closure.
#[macro_export]
macro_rules! define_events {
    ($sink:ident, $event:ty) => {
        /// Adapt a closure to [`Sink::event`], leaving other hooks at their defaults.
        ///
        /// The closure's [`Response`] determines the return type of [`parse`].
        #[inline]
        pub fn events<R: $crate::Response>(emit: impl FnMut($event) -> R) -> impl $sink<R> {
            struct Callback<F>(F);

            impl<R: $crate::Response, F: FnMut($event) -> R> $sink<R> for Callback<F> {
                #[inline(always)]
                fn event(&mut self, event: $event) -> R {
                    (self.0)(event)
                }
            }

            Callback(emit)
        }
    };
}
