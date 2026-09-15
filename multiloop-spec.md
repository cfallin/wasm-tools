# Multiloop

This document defines the local multiloop extension implemented in wasm-tools.
It is a design record for experimentation and a future formal Wasm spec
extension, not a standardized opcode assignment. Any standards effort will
coordinate opcode assignments with the Wasm Community Group / Working Group.

## Overview

A `multiloop` contains N ordered bodies, where N is positive. Each body i has
an ordinary block signature Pi -> Ri. Execution initially enters body 0.
Normal completion of body i falls through to body i+1; normal completion of the
last body exits the region. Branches may enter any body, including previously
completed bodies, enabling irreducible control flow.

The region introduces exactly N labels. At the top level of *every* body,
label depth i targets body i, independently of the currently executing body.
Depth N refers to the next enclosing label. There is no separate multiloop exit
label, by analogy with an ordinary `loop`, whose sole label targets its entry.
Nested constructs add their usual labels above the multiloop's labels.

All bodies remain branch targets until the whole region exits. A body boundary
does not remove a label. The region's overall signature is P0 -> R(N-1).

## Binary encoding

Two prefixed instructions are added:

| Instruction | Encoding | Immediate |
| --- | --- | --- |
| `multiloop` | `0xfc 0x17` | N as varuint32, then N blocktypes |
| `label` | `0xfc 0x18` | none |

The prefixed subopcode is encoded as varuint32, as with other `0xfc`
instructions. Each blocktype uses the existing Wasm blocktype encoding (empty,
single result, or signed type index referring to a function type). Existing
multi-value/type-index feature rules continue to apply.

A complete region has this shape:

```
0xfc 0x17  N  blocktype[0] ... blocktype[N-1]
0xfc 0x18  instruction*          ;; body 0
0xfc 0x18  instruction*          ;; body 1
...
0xfc 0x18  instruction*          ;; body N-1
0x0b                            ;; one final end
```

The first `label` is explicit, even though its position is unambiguous. Exactly
N labels occur at the region's own nesting level, including that first label.
`label` is a body delimiter and carries no binary signature: signatures are
all present in the entry header, allowing streaming validation and translation.
Nested control forms must be closed before a sibling label can appear.

Reject N=0, a missing first label, any instruction between the header and first
label, too few or too many labels, or a label outside an immediately enclosing
multiloop. Nested multiloops count their own labels independently. Only the
final `end` closes a multiloop; ordinary nested forms retain their own `end`s.
The local implementation caps N at 100,000 and applies normal decoder bounds
checks before allocating the signature vector. This cap is an implementation
limit, not a semantic requirement.

## Text format

Flat text attaches signatures to the labels:

```wat
multiloop
  label (param i32) (result i32)
    ;; body 0
  label (param i32) (result i32)
    ;; body 1
end
```

Folded text groups each body in an explicit `label` form:

```wat
(multiloop
  (label (param i32) (result i32)
    a
    b
    c)
  (label (param i32) (result i32)
    d
    e))
```

Here `a` through `e` stand for instructions; nested expressions use ordinary
folded instruction syntax. There is no implicit single-expression body form.
The `label` parentheses delimit bodies and the `multiloop` parentheses delimit
the region; the folded form contains no explicit `end`.

Each label accepts an ordinary block type use, including `(type $t)` and inline
`(param ...)` / `(result ...)` annotations. An omitted type use denotes the
empty signature. Inline annotations must agree with a referenced type, under
the ordinary text-format rules. Body labels are addressed numerically in this
initial implementation; named body labels and a named region exit are not
introduced. Names on enclosing ordinary constructs remain usable, with the
multiloop's N labels included when resolving relative depths.

Text parsing buffers the region sufficiently to collect all label signatures
and emit them in the binary header. This does not impose a requirement that
signatures appear in the text header: binary consumers can still operate in a
single streaming pass. Flat and folded forms serialize to the same binary.
Printers support both forms, including nested multiloops.

## Static semantics

Resolve every body blocktype under the existing blocktype rules. Require
Ri = P(i+1) for every adjacent pair of bodies. This is exact equality of the
resolved value-type sequences, independently of whether fallthrough happens
to be unreachable. Branches use the ordinary operand compatibility rules.

Validate the region with one persistent control frame containing:

- the complete owned list of body signatures;
- an active body index and an initial awaiting-first-label state;
- the operand-stack base height;
- the ordinary unreachable and local-initialization bookkeeping;
- a cumulative logical label-stack height up to and including this frame.

The frame contributes N logical labels, rather than one. Ordinary frames
contribute one. Resolving a branch depth traverses frames using these label
counts, selecting the appropriate body signature when the target is inside a
multiloop. The branch argument types for body i are Pi, as for a loop entry.
The cumulative height makes the public logical control-stack-height query
constant time while keeping a single physical frame for a multiloop.

On the header, consume P0 under the ordinary block-entry rules and establish
the frame's base height, then make P0 available to body 0. The first label
merely starts that body; it does not validate an empty preceding body or reset
entry arguments. On each subsequent sibling label, validate the preceding
body's Ri and exact stack height using ordinary end-of-body rules, restore
local-initialization state to the region-entry baseline, and begin the next
body with P(i+1) above the same base height. Reset its unreachable state under
the ordinary validation discipline: each body is a possible branch entry,
even if the previous body's fallthrough was unreachable.

Body-entry reachability is deliberately conservative; validation does not
compute which bodies have an actual path from body 0 through the inner control
flow graph. Every label starts an independently type-checked body with its
specified parameters and a reset unreachable state. A body with no incoming
branches and no reachable fallthrough still has to satisfy its ordinary typing
and completion rules; lack of an actual path does not grant operand-stack
polymorphism. As with ordinary nested Wasm control constructs, this validation
reset also applies when the header occurs in an unreachable enclosing context.

For translation, if the multiloop header is reachable, every body entry is
considered potentially reachable, regardless of the predecessors encountered
so far or whether any runtime path to that body exists. A later body can add a
predecessor to an earlier body. If the header is unreachable, translation may
skip all bodies. This rule avoids requiring inner-graph reachability analysis
during streaming translation; subsequent compiler analysis may remove bodies
that are actually unreachable. It does not add execution paths to the dynamic
semantics: execution still initially enters only body 0, and other bodies are
entered only by an actual fallthrough or branch.

The final `end` validates the last body's result sequence, removes the one
region frame, and exposes R(N-1) in the enclosing context. Ordinary
unreachable-stack polymorphism applies within each body. Nested frames and
nested multiloops follow the same rules recursively.

There are two distinct arity queries: the current active body's signature
controls body completion, while branch label zero always uses P0. For example,
while validating body 1, its closing delimiter must use R1 even though `br 0`
targets body 0 with P0. An active-frame query therefore cannot generally be
implemented by looking up branch label zero.

## Dynamic semantics

A runtime model uses one administrative region entry carrying the list of
body continuations, their signatures, the region operand-stack base, and the
active body index. This entry owns all N body labels throughout execution.
There is no partially popped chain of body frames or need to reconstruct body
frames when jumping backward or forward.

Entering a multiloop preserves the enclosing operand-stack prefix, consumes
P0 values, installs the region entry, and executes body 0 after its first label
with those values as its entry operands. At normal completion of a non-final
body, retain its Ri values and transfer to the instruction after the next
label with those values as P(i+1). Update only the active body index; retain
all region labels and the same enclosing stack prefix.

A branch to body i carries Pi values. Unwind any control constructs nested
inside the region, discard the source body's temporary operands down to the
region base, retain the multiloop entry, set its active index to i, and execute
body i *after* its label with the branch arguments. This is an entry transfer,
not execution of the delimiter's fallthrough behavior. A branch to the current
body restarts it, just as an ordinary loop branch restarts a loop. Branches to
other bodies work identically in either direction.

Branches outside the region unwind the entire region entry under ordinary
Wasm branch semantics. There is no branch depth that exits just this region
without targeting an enclosing label; use an enclosing `block` when an
explicit region exit is desired. `br_if`, `br_table`, and other existing branch
forms resolve depths and branch argument types through the same expanded
logical label environment.

Normal completion of the last body removes the region entry and returns its
R(N-1) values to the enclosing continuation. Traps, returns, and exception
unwinding retain their ordinary Wasm behavior. This model will later be
formalized with administrative instructions and reduction rules in a Wasm
spec extension; it is also the model used by the validator's persistent frame.

## Scope

wasm-tools provides parsing, encoding, validation, text resolution, printing,
and reencoding behind an opt-in `multiloop` validation feature. The opcode
names and comments describe the construct directly, without lifecycle labels.
Wasmtime support will follow in its Wasm-to-CLIF translator in crates/cranelift.
No new runtime value types, memory operations, or host APIs are required.
