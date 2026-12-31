const { theme, ...defaults } = settings;
const options = { ...defaults, theme: theme || readTheme(), ...overrides };
