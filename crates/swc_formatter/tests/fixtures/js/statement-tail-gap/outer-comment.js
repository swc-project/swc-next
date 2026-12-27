for (const value of values) {
  if (value.active) {
    add(value);
  } else if (value.expired) {
    remove(value);
  } // condition

} // loop
