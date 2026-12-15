# Hierarchical Programming for Human–AI Collaboration

## 1. Vision

Design a programming language and architecture optimized for human understanding at every level of granularity, rather than for ease of manual code generation. As coding agents become more capable, they can absorb the cost of decomposition, explicit interfaces, implementation, optimization and proof construction. Human attention remains scarce.

The central objective is **scale-invariant comprehensibility**: a developer should be able to inspect any component, understand its purpose and behavior at the chosen abstraction level, and descend into its implementation only when necessary. A larger system should primarily become deeper, rather than presenting more complexity at each level.

Correctness, computational efficiency and verifiability are fundamental requirements. Ease of writing code by hand and source-code brevity are secondary.

## 2. Architectural model

Represent a program as a rooted tree of components. Each component owns its immediate children and exposes an explicit contract. The directory hierarchy, component ownership and permitted communication topology should coincide.

At each node, the human sees only:

- Purpose and behavioral contract.
- Typed inputs and outputs.
- Private state and declared effects.
- Immediate children and their contracts.
- Local control flow, data flow and composition.
- Verification status and relevant performance guarantees.

The same representation applies recursively, from the entire application down to primitive computations. Aim initially for five to seven immediate children per component, treating that number as an experimental design parameter rather than a proven cognitive limit.

### Architectural invariants

1. Every non-root component has exactly one parent.
2. Intercomponent communication occurs only across parent–child edges.
3. Imports may reference immediate children, but not siblings or unrelated subtrees. Parent-provided services are accessed through declared ports, not reverse imports.
4. Shared functionality is owned by a common ancestor, preferably the lowest common ancestor of its consumers.
5. Parents coordinate children; children encapsulate computation and state.
6. All cross-boundary data, requests and effects are explicit and typed.
7. No ambient authority, hidden shared mutable state, unrestricted callbacks, or runtime mechanisms that bypass the hierarchy.
8. A subtree may be replaced by another implementation satisfying the same contract, including applicable effect and resource guarantees.

## 3. Shared dependencies and communication

Consider two components B and C that both need D. A conventional dependency graph contains a diamond. In the proposed architecture, their common parent A owns D and coordinates its use.

```text
        A
      / | \\
     B  D  C
```

For a pure transformation, A can evaluate D and supply the result to B and C:

```text
component A:
    children: B, C, D
    compose(x):
        y = D.transform(x)
        return B.compute(y) + C.compute(y)
```

If B needs D dynamically, B sends a typed request to A, which invokes D and returns the result. B never receives a direct reference to D. Requests spanning deeper subtrees travel through their lowest common ancestor.

Computing D once is valid only when its semantics permit reuse; stateful or effectful calls must preserve their required ordering and multiplicity.

Distinguish three graphs:

- **Ownership and import graph:** a rooted tree of components, with imports directed downward.
- **Source-level communication graph:** the same tree, with messages allowed in either direction through declared interfaces.
- **Logical computational dependency graph:** may be a DAG or contain feedback over time. Shared data dependencies need not be duplicated.

The optimized machine representation may inline or fuse operations, provided it preserves the specified semantics and security properties. If physical runtime mediation is itself a requirement, such optimizations must preserve that mediation as well.

## 4. Mathematical foundation and limitations

For any finite graph G and a tree T containing its vertices, each edge of G can be represented by the unique path between its endpoints in T. This establishes the existence of tree-mediated communication without requiring duplication of the original components. It does not establish preservation of latency, concurrency, deadlock freedom or resource consumption; those require additional design and verification.

Hoisting shared dependencies to common ancestors is always structurally possible in a finite hierarchy, but may concentrate responsibilities at the root. The challenge is to find a decomposition with small, meaningful interfaces.

Relevant mathematical foundations include:

- **Carving width:** minimizes the maximum number of graph edges crossing a cut induced by a decomposition tree.
- **Treewidth and graph separators:** characterize structural coupling and identify relatively independent regions.
- **Communication complexity:** studies the information exchange required to perform distributed computations.
- **Compositional verification:** establishes system properties using local contracts and proofs.

For a fixed component graph, let S be the components below a tree edge. A simple boundary-width measure is the number of original dependency edges crossing from S to its complement. Minimizing the maximum such width over decomposition trees is related to carving width. Dense graphs can force large boundaries, so bounded interface complexity is not universally guaranteed.

A proposed optimization objective is:

```text
minimize  α·interface_width + β·local_complexity
        + γ·communication_cost + δ·redundancy + ε·depth
```

Subject to behavioral correctness, architectural isolation and performance requirements. The weights and measures are research choices. Edge counts are only proxies for semantic complexity: a single opaque interface may be harder to understand than several simple ones.

## 5. Language and execution strategy

Separate programming in the large (components, contracts, effects, composition) from programming in the small (algorithms and primitive computations).

Build a hierarchical composition DSL with a canonical structured representation, and initially use a restricted Rust subset for leaf computations. Avoid inventing an entire general-purpose language before validating the architecture.

Rust is attractive for native performance, ownership, static typing and minimal runtime. Ordinary safe Rust is insufficient to enforce the proposed topology: globals, channels, callbacks, filesystem access and other capabilities can still create hidden dependencies.

The restricted execution environment should prohibit or tightly control unsafe code, foreign-function interfaces, ambient I/O, shared memory, global mutable state, cross-component executable references and unapproved dependencies. Effects must be granted through typed capabilities. Macros and generated code must be checked after expansion or excluded from the trusted subset.

Use separately instantiated WebAssembly modules with private memories and carefully controlled host imports as a candidate isolation backend. Do not grant unrestricted WASI, network, filesystem or shared-memory access. The host mediates permitted requests and must itself be verified or trusted.

Provide two candidate execution modes:

- **Isolated mode:** enforce communication boundaries at runtime and record auditable traces.
- **Optimized mode:** compile verified components to efficient native code or optimized Wasm, with inlining, fusion, parallelism and copy elimination where proven safe.

Isolation must not silently disappear in optimized mode. Define the security model explicitly: architectural communication and undeclared effects can be controlled, but absolute absence of covert channels through timing, caches or resource contention requires stronger assumptions and isolation mechanisms.

## 6. Formal verification and proof-carrying components

The displayed architecture must be derived from the canonical program representation, not an independently generated diagram or AI-written description that can drift from the implementation.

Each component should carry:

```text
Component
    Formal contract
    Typed ports and declared capabilities
    Private state and invariants
    Child components
    Composition and implementation
    Proof certificate
```

Verify three distinct properties:

1. **Structural conformance:** all permitted communication follows the declared tree; no undeclared effects or shared state are available. Make this decidable by construction using restricted syntax, typing, effect checking and capability validation.
2. **Behavioral conformance:** each implementation refines its formal contract. Use preconditions, postconditions, state invariants and assume-guarantee reasoning. Prove parent behavior using child contracts, with explicit obligations for concurrency, termination and resource bounds when relevant.
3. **Compilation conformance:** the deployed executable preserves the verified semantics and relevant isolation properties. Use a verified compiler, translation validation, or a clearly documented trusted compiler and runtime boundary. Do not claim end-to-end proof if only source verification exists.

Investigate Verus for Rust verification, Lean 4 for formalizing language semantics and metatheory, and Dafny or F* as alternative verification approaches. CompCert is a useful precedent for verified compilation, not a drop-in Rust compiler.

The coding agent generates implementations and proofs; an independent checker accepts or rejects them. Verification results should be bound to exact source and executable versions. Track assumptions, trusted dependencies and unproven obligations explicitly.

Arbitrary program correctness is undecidable in general. Proofs establish stated formal properties under stated assumptions, not that the specification captures every human intention. Natural-language explanations are useful but are not themselves proof certificates.

## 7. Human and agent workflows

The primary development interface should be a navigable component tree. Selecting a node reveals its contract, immediate children, composition and proof status. A human can zoom into any child without being forced to explore unrelated branches. Cross-subtree requirements are visible at their mediating ancestors.

A coding agent operates recursively:

1. Read the current component contract and permitted capabilities.
2. Decompose it into a small set of child contracts.
3. Implement or delegate children independently where possible.
4. Compose the children and construct proofs.
5. Run the independent checker and tests; revise on failure.
6. Return the verified component to its parent.

Native agent operations could include `decompose`, `implement`, `compose`, `hoist`, `verify` and `refactor`. Restrict write scope to the assigned subtree; interface changes require coordination with the parent.

The research hypothesis is that sufficiently complete contracts make sibling implementation decisions approximately conditionally independent. This could reduce context requirements, coordination costs and regression risk, and enable parallel development. It is not guaranteed merely by the tree topology.

A specialized model could eventually be trained on recursive decomposition, contract generation, leaf implementation, composition and proof repair. Reward verified correctness, semantic clarity and measured efficiency rather than just successful code generation.

## 8. Experimental roadmap

### Phase 1 — Validate the architectural hypothesis

Implement a component manifest, strict import validator and explicit communication protocol using Rust. Build a small application and a conventional Rust baseline with equivalent behavior. Use the same coding model and comparable budgets. Include a shared dependency, stateful workflow and asynchronous interaction.

### Phase 2 — Enforce isolation

Add Wasm component isolation and a capability-restricted host. Create adversarial tests that attempt lateral calls, ambient I/O, hidden state sharing and capability leakage. Verify that forbidden communication is rejected rather than merely discouraged.

### Phase 3 — Introduce the composition language

Define a typed DSL and canonical intermediate representation. Generate the human-facing tree directly from that representation. Compile to the isolated backend and investigate optimized native execution.

### Phase 4 — Add proof obligations

Formalize the communication semantics and prove structural conformance. Add component contracts, proof checking and compositional verification. Record the trusted computing base and distinguish verified properties from assumptions.

### Phase 5 — Evaluate at scale

Compare conventional and hierarchical implementations on progressively larger applications, potentially including BirdPress. Use matched requirements, acceptance tests and multiple agent runs. Evaluate both greenfield construction and refactoring of existing software.

## 9. Evaluation criteria

| Dimension | Candidate measurement |
|---|---|
| Human understanding | Accuracy and time to explain or predict a component using only its local view |
| Structural complexity | Branching factor, depth, boundary width and local control-flow complexity |
| Semantic complexity | Contract concepts, invariants, effects and required background knowledge |
| Agent efficiency | Tokens, wall-clock time, cost and context size per accepted change |
| Parallel development | Speedup, interface conflicts and coordination overhead |
| Correctness | Acceptance tests, regression rates and verified obligations |
| Isolation | Rejection of adversarial attempts to bypass declared communication |
| Runtime efficiency | Latency, throughput, memory, communication and compilation overhead |
| Maintainability | Scope of changes, contract stability and successful subtree replacement |

Use blinded comprehension tasks where possible. Test whether readers can reason locally, rather than assuming that a low branching factor proves understandability. Report failures and trade-offs, including cases where strict mediation causes excessive overhead or semantic complexity.

## 10. Open research questions

- Can useful real-world programs generally be decomposed into narrow, semantically meaningful hierarchical interfaces?
- How should state, asynchronous workflows, streaming data and long-lived resources be represented without hidden coupling?
- Can a compiler eliminate mediation overhead while preserving the required observable behavior and security guarantees?
- How much proof generation can agents automate, and at what cost?
- Does the architecture improve agent performance as codebase size grows?
- What formal and empirical measures best capture human comprehensibility?

## Conclusion

The proposal is not simply a new syntax or a coding convention. It is a shift in the optimization target of software engineering: spend machine effort on implementation, decomposition, verification and optimization in order to conserve human cognitive effort.

The guiding principle is that a human should be able to understand any part of a system at the chosen abstraction level, and independently verify that the implementation respects the architecture and formal contracts presented to them.

Start with strict constraints, measure their consequences, and relax them only when evidence demonstrates a compelling reason. The ultimate goal is software that AI can construct efficiently and humans can understand and trust.
