import React from "react";

export type DropMask = 1 | 2 | 4;

export function DropMode({value, onChange, disabled}: {
  value: DropMask;
  onChange: (mask: DropMask) => void;
  disabled?: boolean;
}) {
  return <label className="drop-rule">掉落规则
    <select aria-label="掉落规则" value={value} disabled={disabled}
      onChange={event=>onChange(event.target.value==="4" ? 4 : event.target.value==="2" ? 2 : 1)}>
      <option value="1">普通</option>
      <option value="2">修罗 ≤20</option>
      <option value="4">{"修罗 >20"}</option>
    </select>
  </label>;
}
