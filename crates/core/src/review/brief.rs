//! The review in one screen: what may go wrong, what to read with care and what can be skipped.
//! Every output says the same, because it comes from here.

use serde::Serialize;

use crate::model::{Level, Review, Risk, Signal};

/// How many are named: past this it is not a short list any more.
const MOST: usize = 7;

/// What a review comes down to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Brief<'a> {
    /// What may go wrong, the most serious first.
    pub alerts: &'a [Signal],
    /// How many of them are serious.
    pub serious: usize,
    /// The files that ask for more care, in the order to read them.
    pub careful: Vec<&'a Risk>,
    /// How many other files there are to read after them.
    pub others: usize,
}

/// Reduces a review to what fits in one screen.
#[must_use]
pub fn brief(review: &Review) -> Brief<'_> {
    let to_read: Vec<&Risk> = review
        .risks
        .iter()
        .filter(|risk| !review.skipped_files.contains(&risk.file))
        .collect();
    let careful: Vec<&Risk> = to_read.iter().copied().take(MOST).collect();
    let is_serious = |signal: &&Signal| signal.kind.level() == Level::Serious;
    Brief {
        alerts: &review.signals,
        serious: review.signals.iter().filter(is_serious).count(),
        others: to_read.len() - careful.len(),
        careful,
    }
}
