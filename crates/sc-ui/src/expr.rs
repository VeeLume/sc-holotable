//! Runtime values a binding graph computes: the numbers, integers and
//! booleans behind a formatted text ([`crate::Operand::expr`]), the input
//! that picks a [`crate::TextExpr::Choice`], and the selector of a colour
//! switch ([`ColorSource`]).
//!
//! The graph is kept as the data writes it, with one normalisation: where
//! a node takes either a second input or a constant (`amount` of an
//! arithmetic step, `number` of a comparison, `isTrue` / `isFalse` of a
//! boolean select, the bounds of a clamp), the side without an input is
//! that constant. That reading is taken from the graphs' shapes (`Div`
//! with only `input` and `amount` 60 divides by 60; `Sub` with only
//! `inputB` and `amount` 1 is `1 − inputB`), not from the client's code.
//! An arithmetic step with both inputs and a constant that is not neutral
//! (1 for `Mul` / `Div`, 0 for `Add` / `Sub`) is left [`ValueExpr::Opaque`].
//!
//! Booleans are the numbers 1 and 0.

use serde::{Deserialize, Serialize};

use crate::color::{ColorRole, Rgba};

/// A value computed at runtime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ValueExpr {
    /// A runtime variable by its binding path (`depositinstability`,
    /// `headStats/zeroDamageRange`, `fractureMode`).
    Variable(String),
    /// A component parameter, filled by the canvas hosting the component.
    Parameter {
        /// The parameter's name.
        name: String,
        /// Its value when the host sets none.
        default: f64,
    },
    /// A constant.
    Constant(f64),
    /// `lhs op rhs` (`BindingsNumberArithmatic`).
    Arithmetic {
        /// The operation.
        op: Arithmetic,
        /// Left side.
        lhs: Box<ValueExpr>,
        /// Right side.
        rhs: Box<ValueExpr>,
    },
    /// `input` clamped to `[min, max]`.
    Clamp {
        /// The value.
        input: Box<ValueExpr>,
        /// Lower bound.
        min: Box<ValueExpr>,
        /// Upper bound.
        max: Box<ValueExpr>,
    },
    /// `input` rounded (`BindingsNumberRound`; `places` is its raw
    /// `amount`, read as decimal places).
    Round {
        /// The raw `amount`.
        places: u32,
        /// The value.
        input: Box<ValueExpr>,
    },
    /// `lhs op rhs` as a boolean (`BindingsBooleanFromNumber`).
    Compare {
        /// The comparison.
        op: Comparison,
        /// Left side.
        lhs: Box<ValueExpr>,
        /// Right side.
        rhs: Box<ValueExpr>,
    },
    /// True when every input is (`BindingsBooleanEvaluateAnd`).
    All(Vec<ValueExpr>),
    /// True when any input is (`BindingsBooleanEvaluateOr`).
    Any(Vec<ValueExpr>),
    /// Logical not (`BindingsBooleanInvert`).
    Not(Box<ValueExpr>),
    /// `if_true` when `condition` holds, else `if_false`
    /// (`BindingsNumberFromBoolean`, `BindingsIntegerFromBoolean`).
    Select {
        /// The condition.
        condition: Box<ValueExpr>,
        /// The value when it holds.
        if_true: Box<ValueExpr>,
        /// The value otherwise.
        if_false: Box<ValueExpr>,
    },
    /// The result of the first statement whose conditions all hold on
    /// `input`, else `default` (`BindingsIntegerFromNumberCompare`; the
    /// mining difficulty's statements are disjoint ranges, so the order
    /// does not matter there).
    Classify {
        /// The number classified.
        input: Box<ValueExpr>,
        /// The statements in document order.
        statements: Vec<Statement>,
        /// The result when none holds.
        default: i64,
    },
    /// A node type this crate does not fold.
    Opaque {
        /// The node's DCB struct name.
        type_name: String,
    },
    /// A reference the data leaves empty.
    Missing,
}

/// An arithmetic operation (`BB_BindingsArithmeticType`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arithmetic {
    /// `+`.
    Add,
    /// `−`.
    Sub,
    /// `×`.
    Mul,
    /// `÷`.
    Div,
    /// The smaller.
    Min,
    /// The larger.
    Max,
    /// Remainder.
    Mod,
    /// `lhs` to the power `rhs`.
    Pow,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// A comparison (`BB_ComparisonOperatorType`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Comparison {
    /// `==`.
    Equal,
    /// `!=`.
    NotEqual,
    /// `>`.
    Greater,
    /// `>=`.
    GreaterOrEqual,
    /// `<`.
    Less,
    /// `<=`.
    LessOrEqual,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

impl Comparison {
    /// `lhs self rhs`; `None` for [`Comparison::Unrecognized`].
    pub fn holds(&self, lhs: f64, rhs: f64) -> Option<bool> {
        Some(match self {
            Self::Equal => lhs == rhs,
            Self::NotEqual => lhs != rhs,
            Self::Greater => lhs > rhs,
            Self::GreaterOrEqual => lhs >= rhs,
            Self::Less => lhs < rhs,
            Self::LessOrEqual => lhs <= rhs,
            Self::Unrecognized(_) => return None,
        })
    }
}

/// One statement of a [`ValueExpr::Classify`]: its result when every
/// condition holds on the input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Statement {
    /// `input op value` conditions.
    pub conditions: Vec<(Comparison, f64)>,
    /// The result.
    pub result: i64,
}

impl ValueExpr {
    /// The value for the runtime variables `lookup` gives (by binding
    /// path; a [`ValueExpr::Parameter`] is looked up by its name and falls
    /// back to its default). `None` when a variable is unknown or the
    /// graph holds a node this crate does not fold.
    ///
    /// ```
    /// use sc_ui::{Comparison, ValueExpr};
    /// // Mass shows two decimals below 1 t.
    /// let small = ValueExpr::Compare {
    ///     op: Comparison::Less,
    ///     lhs: Box::new(ValueExpr::Variable("depositmass".into())),
    ///     rhs: Box::new(ValueExpr::Constant(1.0)),
    /// };
    /// assert_eq!(small.eval(&|v: &str| (v == "depositmass").then_some(0.4)), Some(1.0));
    /// ```
    pub fn eval(&self, lookup: &dyn Fn(&str) -> Option<f64>) -> Option<f64> {
        let truth = |b: bool| if b { 1.0 } else { 0.0 };
        Some(match self {
            Self::Variable(v) => lookup(v)?,
            Self::Parameter { name, default } => lookup(name).unwrap_or(*default),
            Self::Constant(c) => *c,
            Self::Arithmetic { op, lhs, rhs } => {
                let (a, b) = (lhs.eval(lookup)?, rhs.eval(lookup)?);
                match op {
                    Arithmetic::Add => a + b,
                    Arithmetic::Sub => a - b,
                    Arithmetic::Mul => a * b,
                    Arithmetic::Div => a / b,
                    Arithmetic::Min => a.min(b),
                    Arithmetic::Max => a.max(b),
                    Arithmetic::Mod => a % b,
                    Arithmetic::Pow => a.powf(b),
                    Arithmetic::Unrecognized(_) => return None,
                }
            }
            Self::Clamp { input, min, max } => input
                .eval(lookup)?
                .max(min.eval(lookup)?)
                .min(max.eval(lookup)?),
            Self::Round { places, input } => {
                let k = 10f64.powi(i32::try_from(*places).ok()?);
                (input.eval(lookup)? * k).round() / k
            }
            Self::Compare { op, lhs, rhs } => {
                truth(op.holds(lhs.eval(lookup)?, rhs.eval(lookup)?)?)
            }
            Self::All(inputs) => {
                let mut all = true;
                for i in inputs {
                    all &= i.eval(lookup)? != 0.0;
                }
                truth(all)
            }
            Self::Any(inputs) => {
                let mut any = false;
                for i in inputs {
                    any |= i.eval(lookup)? != 0.0;
                }
                truth(any)
            }
            Self::Not(input) => truth(input.eval(lookup)? == 0.0),
            Self::Select {
                condition,
                if_true,
                if_false,
            } => {
                if condition.eval(lookup)? != 0.0 {
                    if_true.eval(lookup)?
                } else {
                    if_false.eval(lookup)?
                }
            }
            Self::Classify {
                input,
                statements,
                default,
            } => {
                let x = input.eval(lookup)?;
                let mut out = *default;
                for s in statements {
                    let mut all = true;
                    for (op, v) in &s.conditions {
                        all &= op.holds(x, *v)?;
                    }
                    if all {
                        out = s.result;
                        break;
                    }
                }
                out as f64
            }
            Self::Opaque { .. } | Self::Missing => return None,
        })
    }
}

/// A colour a widget is drawn in, as a binding sets it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ColorSource {
    /// One of several colours picked by an integer
    /// (`BindingsColorFromIntegerSwitch`). The mining scan panel's
    /// instability and resistance: `-1` green, `0` the style's `Bright`,
    /// `1` its `Critical`, picked by how the shown value compares with the
    /// unmodified one.
    Switch {
        /// The integer that picks.
        selector: ValueExpr,
        /// Integer → colour.
        options: Vec<(i64, ColorValue)>,
        /// The colour when no option matches.
        default: Option<ColorValue>,
    },
    /// A binding node this crate does not fold.
    Opaque {
        /// The node's DCB struct name.
        type_name: String,
    },
}

impl ColorSource {
    /// The colour for the runtime variables `lookup` gives; `None` when
    /// the selector does not evaluate ([`ValueExpr::eval`]).
    pub fn pick(&self, lookup: &dyn Fn(&str) -> Option<f64>) -> Option<&ColorValue> {
        let Self::Switch {
            selector,
            options,
            default,
        } = self
        else {
            return None;
        };
        let n = selector.eval(lookup)?;
        options
            .iter()
            .find(|(k, _)| *k as f64 == n)
            .map(|(_, c)| c)
            .or(default.as_ref())
    }
}

/// One colour as the data gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ColorValue {
    /// A fixed colour (a solid colour, or a colour record followed to one).
    Solid(Rgba),
    /// A role of the style the widget is drawn under: resolve it with
    /// [`crate::Style::color`] for the canvas's or the ship's brand style.
    Role {
        /// The role.
        role: ColorRole,
        /// Opacity applied to it.
        alpha: f32,
    },
    /// A colour this crate does not resolve.
    Opaque {
        /// The colour node's DCB struct name.
        type_name: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(v: &str) -> Box<ValueExpr> {
        Box::new(ValueExpr::Variable(v.into()))
    }

    #[test]
    fn colour_switch_follows_the_comparison_with_the_unmodified_value() {
        // The scan panel's instability: 0 when equal to the unmodified
        // value, else -1 below and 1 above.
        let shown = var("shown");
        let selector = ValueExpr::Select {
            condition: Box::new(ValueExpr::Compare {
                op: Comparison::Equal,
                lhs: shown.clone(),
                rhs: var("unmodified"),
            }),
            if_true: Box::new(ValueExpr::Constant(0.0)),
            if_false: Box::new(ValueExpr::Select {
                condition: Box::new(ValueExpr::Compare {
                    op: Comparison::Less,
                    lhs: shown,
                    rhs: var("unmodified"),
                }),
                if_true: Box::new(ValueExpr::Constant(-1.0)),
                if_false: Box::new(ValueExpr::Constant(1.0)),
            }),
        };
        let source = ColorSource::Switch {
            selector,
            options: vec![
                (
                    0,
                    ColorValue::Role {
                        role: ColorRole::Bright,
                        alpha: 1.0,
                    },
                ),
                (
                    1,
                    ColorValue::Role {
                        role: ColorRole::Critical,
                        alpha: 1.0,
                    },
                ),
            ],
            default: None,
        };
        let at = |shown: f64| {
            move |v: &str| match v {
                "shown" => Some(shown),
                "unmodified" => Some(13.77),
                _ => None,
            }
        };
        let role = |c: Option<&ColorValue>| match c {
            Some(ColorValue::Role { role, .. }) => Some(*role),
            _ => None,
        };
        assert_eq!(role(source.pick(&at(13.77))), Some(ColorRole::Bright));
        assert_eq!(role(source.pick(&at(18.60))), Some(ColorRole::Critical));
        assert_eq!(source.pick(&at(10.0)), None);
    }

    #[test]
    fn classify_takes_the_statement_that_holds() {
        let c = ValueExpr::Classify {
            input: var("x"),
            statements: vec![
                Statement {
                    conditions: vec![(Comparison::Less, 0.0)],
                    result: 0,
                },
                Statement {
                    conditions: vec![(Comparison::GreaterOrEqual, 0.0), (Comparison::Less, 2.0)],
                    result: 1,
                },
            ],
            default: 7,
        };
        let at = |x: f64| move |_: &str| Some(x);
        assert_eq!(c.eval(&at(-1.0)), Some(0.0));
        assert_eq!(c.eval(&at(1.5)), Some(1.0));
        assert_eq!(c.eval(&at(5.0)), Some(7.0));
    }
}
