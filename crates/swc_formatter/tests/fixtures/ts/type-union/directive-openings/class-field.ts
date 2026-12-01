class Component {
  // @ts-expect-error unresolved props
  field:
    A | B | C = value;
}
