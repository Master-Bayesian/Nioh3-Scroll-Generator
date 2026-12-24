type ScrollValueStatus =
  | { kind: "native" }
  | { kind: "inherited"; sourceRarity: 4 | 3 }
  | { kind: "pending" }
  | { kind: "non_native" };

export function scrollValueClassification(
  raw: number,
  rarity: number,
  lookup: (rarity: number) => readonly number[] | undefined,
): ScrollValueStatus {
  const current = lookup(rarity);
  if (!current) return { kind: "pending" };
  if (current.includes(raw)) return { kind: "native" };
  for (const sourceRarity of [4, 3] as const) {
    if (sourceRarity >= rarity) continue;
    const values = lookup(sourceRarity);
    if (!values) return { kind: "pending" };
    if (values.includes(raw)) return { kind: "inherited", sourceRarity };
  }
  return { kind: "non_native" };
}
