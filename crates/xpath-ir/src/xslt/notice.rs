//! CONFORMANCE NOTICES (cl plan-0727, decision 1247): what this processor is
//! known to get wrong, said where a stylesheet meets it. A notice never
//! changes a result. A cause the compiler can see is found once, in the
//! stylesheet's tree ([`super::compile`]'s walk), and is on the compiled
//! [`super::Stylesheet`]; a condition only a run meets sets its cause's bit in
//! the kernel ([`xdm::notice`]: a thread's word, nothing formatted), and the
//! outcome lists the bits, once each.
//!
//! THE BASIS. XSLT 3.0 §2.14 Error Handling: `an implementation may report any
//! condition found during static analysis as a warning, provided that this does
//! not prevent the stylesheet being evaluated as described by this
//! specification'. XPath 3.1 §2.3.1 Kinds of Errors: `an implementation may
//! raise warnings, either during the static analysis phase or the dynamic
//! evaluation phase. The circumstances in which warnings are raised, and the
//! ways in which warnings are handled, are implementation-defined'. Strict mode
//! does prevent the evaluation, so it is the host's to ask for, and its error's
//! code is in a namespace of this implementation's own ([`ERROR_NS`]), as XPath
//! 3.1 §2.3.2 Identifying and Reporting Errors has an error named by a QName.

use xdm::{QName, XdmError};

/// The namespace of the strict mode's error code.
pub const ERROR_NS: &str = "urn:cl-xml-vocabularies:conformance";
/// Its local name.
pub const ERROR_CODE: &str = "NONCONFORMING";

/// One notice: the cause by name, the section it departs from, where the
/// construct is, and what this processor does.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub cause: String,
    pub spec: String,
    pub location: String,
    pub what: String,
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "conformance notice {} ({}) at {}: {}", self.cause, self.spec, self.location, self.what)
    }
}

/// The error strict mode gives in place of a result: none where NOTICES is
/// empty.
pub fn strict(notices: &[Notice]) -> Result<(), XdmError> {
    match notices.first() {
        None => Ok(()),
        Some(n) => {
            let mut e = XdmError::new(ERROR_CODE, n.to_string());
            e.name = Some(Box::new(QName { prefix: Some("cnf".into()), namespace: Some(ERROR_NS.into()), local: ERROR_CODE.into() }));
            Err(e)
        }
    }
}

/// The kernel's BITS as notices, each at the first place in the stylesheet
/// SITES give for it, else at BASE.
pub(super) fn of_bits(bits: u64, sites: &[(u64, String)], base: &str) -> Vec<Notice> {
    xdm::notice::CAUSES
        .iter()
        .filter(|c| bits & c.bit != 0)
        .map(|c| Notice { cause: c.id.into(), spec: c.spec.into(), what: c.what.into(), location: sites.iter().find(|(b, _)| *b == c.bit).map_or_else(|| base.to_string(), |(_, at)| at.clone()) })
        .collect()
}
