# Validation

`sample-2026-10-30-seed1.csv` is the edge-precision sample of
[METHODOLOGY.md §7](../docs/METHODOLOGY.md#7-validation-plan): 300 edges
from the build of the kaikki.org dump of 30 October 2026, 30 from each
stratum (explicit or inferred × inherited, borrowing, derived, component,
other). It was drawn with

```sh
wordtrail sample --db wordtrail.db --seed 1 --out sample-2026-10-30-seed1.csv
```

and the same database and seed draw the same rows.

## How to review a row

1. Open `page`, the entry whose etymology gave the edge (`stated_by`).
2. Read its etymology for that language section.
3. Fill in `verdict`:
   - **correct**: the page says that `child` comes from `parent` by this
     relation (for inferred rows, that the prose chain links these two,
     e.g. "…*child*, from *parent*…");
   - **wrong**: the page does not say it, or says something else (other
     direction, other relation, an alternative presented as a chain);
   - **unclear**: the page changed since the dump, or the statement is
     ambiguous.
4. Use `note` for anything a reader would need to understand the verdict.

Precision is reported per stratum as correct / (correct + wrong), with the
count of unclear rows beside it. The judgement is about what Wiktionary
says, not about whether the etymology itself is right.
