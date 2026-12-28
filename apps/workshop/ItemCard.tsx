import React from "react";
import "./item-card.css";

/** The one look shared by scrolls, equipment and soul cores: see item-card.css. */
export function RarityMark({ rarity }: { rarity: number }) {
  return <span className="rarity-mark">R{rarity}</span>;
}

export const levelText = (level: number, plus?: number | null) => "Lv." + level + (plus ? " +" + plus : "");

export function ItemCard({ title, rarity, level, tags, facts, footer, className = "", children }: {
  title: React.ReactNode;
  rarity: number;
  /** Shown small beside the title, usually levelText(). */
  level?: React.ReactNode;
  tags?: React.ReactNode;
  facts?: [label: React.ReactNode, value: React.ReactNode][];
  footer?: React.ReactNode;
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <article className={"item-card rarity-" + rarity + (className && " " + className)}>
      <header>
        <div>
          <h2 className="scroll-title">{title}</h2>
          {level != null && <small>{level}</small>}
          {tags && <span className="item-tags">{tags}</span>}
        </div>
        <RarityMark rarity={rarity} />
      </header>
      {!!facts?.length && (
        <div className="scroll-hero">
          <div>{facts.map(([label, value], i) => <p key={i}>{label}<strong>{value}</strong></p>)}</div>
        </div>
      )}
      {children}
      {footer && <footer>{footer}</footer>}
    </article>
  );
}
