//! The XForms processing model in Rust (cl plan-0240; decision 402, stage
//! 1): the CL oracle's FormModel (the parent's xforms/src/form-*.lisp) over
//! the same inputs — the compiled-form IR the Lisp image's compiler makes
//! (XSLT, which stays AOT) and the source form — with every expression
//! read at RUN TIME by the port's own parser (xpath-parse) and evaluated
//! on xpath-ir, never through the AOT path.
//!
//! - [`model`]: the state, construction, rebuild, recalculate over the
//!   compiled graph, the model item properties, revalidate;
//! - [`events`]: run-time objects, the event flow, the deferred update,
//!   initialization, refresh;
//! - [`actions`]: the actions (if and while included) and the write surface;
//! - [`functions`]: the XForms function library (with [`hash`], [`dates`]);
//! - [`feed`]: the change feed's batches;
//! - [`targets`]: feed keys, object state, the controller's verbs;
//! - [`scene`]: the generic scene and its canonical frames (decision 405);
//! - [`trace`]: the trace replay's runner.
//!
//! The profile is XPath 3.1's (the device engines' language, form-model.lisp's
//! +DEFAULT-EXPRESSION-PROFILE+), its failure policy XForms 2.0's stand-ins;
//! a host may ask for the form's expressions to be read as XPath 4.0
//! ([`HostOptions`]'s language_version, cl plan-0336), the default 3.1.
//! The host gives a FormModel its local time zone and random()'s seed at
//! creation ([`HostOptions`]; cl plan-0304, decisions 460 and 461); a
//! host's probe that fails is the host's error alone (decision 459); a fatal
//! error halts the model, which refuses every later operation (decision
//! 495). Not here (stage 2 and later), each REFUSED by name, never
//! approximated (decision 462, [`model::stage1_refusal`]): at creation, the
//! XPath 1.0 compatibility profile, a model's XML Schema and attribute value
//! templates (the authored scene); when used, submission; an instance's src
//! or resource is the oracle's xforms-link-exception.

pub mod actions;
pub mod dates;
pub mod dom;
pub mod eval;
pub mod events;
pub mod feed;
pub mod functions;
pub mod hash;
pub mod model;
pub mod scene;
pub mod targets;
pub mod trace;

pub use model::{FormModel, Generation, Halt, HostOptions, Profile};
pub use scene::SceneProducer;
