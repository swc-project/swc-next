class Styles {
  [key] = `${measure(element.firstChild, element.lastChild)}px`;
  [key as string] = 12345678901234567890123456789012345678901234567890;
  [catalog[entry]] = tag`value: ${longConfigurationEntry.currentValue}`;
}
