//! cl plan-0458 (decision 734): the XForms host sets no limit by default;
//! a device's limits are its host's, set only after the port's bands are
//! run on that device.

#[test]
fn no_limit_is_set_by_default() {
    assert_eq!(weft_xforms::model::HostOptions::default().limits, xpath_ir::ctx::Quota::default());
    assert_eq!(xpath_ir::ctx::Quota::default(), xpath_ir::ctx::Quota { steps: None, deadline: None, memory: None, stack: None });
}
