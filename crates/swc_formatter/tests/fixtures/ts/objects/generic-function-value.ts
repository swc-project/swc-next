const mocks = {
  telemetry: vi.fn<(args: { environmentId: EnvironmentId }) => Atom.Atom<AsyncResult.AsyncResult<ResourceTelemetrySnapshot, MonitorError>>>(),
};
