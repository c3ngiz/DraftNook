# Milestone 16: variants and properties

**Status:** done, merged on 2026-12-23  
**Branch:** `m16-variants-and-properties`  
**Based on:** [MVP.md](../../MVP.md), section 9, M16  
**Features:** CMP-5, CMP-6, CMP-9  
**Needs:** M15 merged

## Result

Built as planned, in 5 commits, and one more for the example. What differs from the plan:

- A variant has no field `variant`. Its name is the only place for the values, as in `Size=Large, Type=Primary`. So both can never contradict each other.
- The properties of variants are stored in their set. Combining components merges properties with the same name and type.
- An instance stores its values in the same list as its other changes, by the ID of the property. So reset, nested instances and switching work without extra code.
- Several layers can use the same property.

Limits:

- A design that is pasted into another file loses the instance-swap properties of its components, because the components they refer to are missing there (M29).
- A copy of a variant inside its set is an instance. "Add variant" creates a new variant.

Not tried in the app: opening a documentation link in the browser. The check of the address has a test.

## Goal

One button component offers size, type, icon and label in the inspector, as in professional design systems.

**Not in this milestone:** interactive states in prototypes (M26).

**Try at the end:** one button with size, type and optional icon.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: add component sets` | Variants belong together |
| 2 | `editor: switch variants` | A dropdown per property |
| 3 | `doc: add boolean and text properties` | Settings with names |
| 4 | `doc: add instance-swap properties` | Exchange the icon |
| 5 | `app: add component descriptions` | Documentation |

### Commit 1: `doc: add component sets`

Result: Variants belong together

**Build:** `NodeKind::ComponentSet` contains only components. Each has `variant: BTreeMap<String, String>`, for example `Size=Large, Type=Primary`. "Combine as variants" reads values from names such as `Button/Large/Primary`.

**Choices:** two components with the same combination are shown as a conflict and not refused, so that you can repair them step by step.

**Test:** reading names, conflicts, removing a component from the set.

### Commit 2: `editor: switch variants`

Result: A dropdown per property

**Build:** the instance changes to the component whose values match best. Overrides move along by the rule from M13: same name, same kind, same place in the tree. Two values such as `true` and `false` appear as a toggle.

**Test:** a missing combination chooses the nearest one. The label stays while switching the size.

### Commit 3: `doc: add boolean and text properties`

Result: Settings with names

**Build:** `Component.properties: Vec<Property>` with a stable ID, name, type and default value. Layers in the component point to a property for visibility or text. The instance stores values by property ID.

**Choices:** a value of a property and an override of the same field cannot both exist: editing the text on the canvas changes the property.

**Test:** renaming a property keeps the values of all instances.

### Commit 4: `doc: add instance-swap properties`

Result: Exchange the icon

**Build:** a property of the type instance with a list of preferred components. The picker shows previews and a search.

**Test:** the loop check of M13 also applies here.

### Commit 5: `app: add component descriptions`

Result: Documentation

**Build:** description and link on components and sets, shown in Assets, in the inspector of an instance and later in dev mode. Links open only on click and only with `https`.

**Test:** `file:` and `javascript:` links are refused.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance. Based on the resolve step from M13.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Overrides get lost when switching | The rule is a function with its own test table. Collect cases while using it |

## Done when

- [x] All 5 commits exist, and the app runs at each one
- [x] A button with 3 sizes, 2 types, an optional icon and a label can be operated in the inspector alone
- [x] The Marlow example uses this button everywhere
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m16-variants-and-properties` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why do properties have an ID in addition to a name?
