rows
  .filter(Boolean)
  .map((row) => <Item style={{
    color: row.color,
  }} selected={row.selected}>{row.name}</Item>);
