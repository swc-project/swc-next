const factories = [(requestAuthenticationContext, applicationConfiguration, otherConnectionOptions) => (item) => item];

consume([[async (requestAuthenticationContext, applicationConfiguration, otherConnectionOptions) => (item) => item]]);

const shortFactories = [(options) => (item) => item];

const handlers = [(requestAuthenticationContext, applicationConfiguration, otherConnectionOptions) => requestAuthenticationContext];
