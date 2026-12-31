// A project's own file of declarations; the proofs name lines 8 and 14.

use gherkin_cargo_test::Features;

pub type Check = Box<dyn Fn() -> bool>;

pub fn declare(f: Features, name: &str, why: &str, check: Check) -> Features {
    f.need(name, why, check)
}

// A second place that declares a need: the copy somebody forgot to remove when
// the declarations moved into a file of their own.
pub fn declare_again(f: Features, name: &str, why: &str, check: Check) -> Features {
    f.need(name, why, check)
}
