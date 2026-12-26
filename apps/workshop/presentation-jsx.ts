import React from "react";
import { isFileLiteral, localize } from "./presentation";
import { isFailureText, publicError } from "./public-errors";
/** Translate only rendered DOM text. Query values, keys and callbacks stay intact. */
export function localizedElement(
  type: React.ElementType,
  props: any,
  ...children: any[]
): React.ReactElement {
  if (typeof type !== "string")
    return React.createElement(type, props, ...children);
  // File names and hashes in consent labels are identities. Keep the exact
  // text and title, including repeated spaces, with React's normal escaping.
  if (type === "code" || props?.translate === "no") {
    return React.createElement(type, {
      dir: "auto", ...props, translate: "no",
      style: { ...props?.style, whiteSpace: "pre-wrap", unicodeBidi: "isolate", overflowWrap: "anywhere" },
    }, ...children);
  }
  const translateChild = (value: any): any => {
    if (Array.isArray(value)) return value.map(translateChild);
    if (typeof value !== "string") return value;
    // A few legacy alert elements receive a bare code from errorText.
    // Ordinary labels, translated sentences and file names have no such contract.
    if (props?.role === "alert" && /^[A-Z][A-Z0-9_]{1,63}$/.test(value) && isFailureText(value))
      return localize(publicError(value));
    return localize(value);
  };
  const rendered = { ...props };
  for (const name of ["aria-label", "title", "placeholder", "alt"])
    if (typeof rendered[name] === "string" && !isFileLiteral(rendered[name]))
      rendered[name] = localize(rendered[name]);
  // A translated option must not change its implicit form value.
  if (
    type === "option" &&
    rendered.value === undefined &&
    children.every((v) => typeof v === "string" || typeof v === "number")
  )
    rendered.value = children.join("");
  return React.createElement(type, rendered, ...children.map(translateChild));
}
