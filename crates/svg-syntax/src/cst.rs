//! The runtime the generated grammar ([`crate::path_grammar`]) runs on:
//! the input, a position, and the parse as a flat list of events, one
//! [`Event::Open`] / [`Event::Close`] pair per production matched.
//!
//! Every generated function keeps one contract: on failure it leaves the
//! position and the events as it found them ([`Parser::mark`] /
//! [`Parser::reset`]). [`Parser::longest`] is §8.3.9's "consume as much of
//! a given BNF production as possible": every alternative is tried from the
//! same place and the one that ends furthest is kept (the first of equals),
//! its events with it.

use crate::path_grammar::Rule;

/// One step of the parse: a production opened at a byte offset, or the
/// innermost open one closed at a byte offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Open(Rule, usize),
    Close(usize),
}

/// A place to come back to: a position and a length of the event list.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pos: usize,
    events: usize,
}

pub struct Parser {
    input: Vec<u8>,
    pos: usize,
    events: Vec<Event>,
}

impl Parser {
    pub fn new(input: &str) -> Parser {
        Parser { input: input.as_bytes().to_vec(), pos: 0, events: Vec::new() }
    }

    /// The first byte offset not consumed.
    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn mark(&self) -> Mark {
        Mark { pos: self.pos, events: self.events.len() }
    }

    pub fn reset(&mut self, m: Mark) {
        self.pos = m.pos;
        self.events.truncate(m.events);
    }

    /// Open a node for RULE here; the mark undoes it ([`Parser::abandon`]).
    pub fn open(&mut self, rule: Rule) -> Mark {
        let m = self.mark();
        self.events.push(Event::Open(rule, self.pos));
        m
    }

    /// Close the innermost open node here.
    pub fn close(&mut self) {
        self.events.push(Event::Close(self.pos));
    }

    /// Undo a node opened at M, and everything matched since.
    pub fn abandon(&mut self, m: Mark) {
        self.reset(m);
    }

    /// A literal: the bytes S here.
    pub fn lit(&mut self, s: &[u8]) -> bool {
        if self.input[self.pos..].starts_with(s) {
            self.pos += s.len();
            true
        } else {
            false
        }
    }

    /// A character given by code (#xN): the byte B here.
    pub fn byte(&mut self, b: u8) -> bool {
        if self.input.get(self.pos) == Some(&b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// LONGEST-MATCH alternation: each of ALTS from here; the one ending
    /// furthest wins, the first of equals; none, and nothing moves.
    pub fn longest(&mut self, alts: &[fn(&mut Parser) -> bool]) -> bool {
        let start = self.mark();
        let mut best: Option<(usize, Vec<Event>)> = None;
        for alt in alts {
            if alt(self) && best.as_ref().map_or(true, |(end, _)| self.pos > *end) {
                best = Some((self.pos, self.events.split_off(start.events)));
            }
            self.reset(start);
        }
        match best {
            Some((end, events)) => {
                self.events.extend(events);
                self.pos = end;
                true
            }
            None => false,
        }
    }
}
