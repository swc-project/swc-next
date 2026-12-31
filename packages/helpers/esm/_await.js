// A yielded promise is observable to the consumer. An awaited one instead
// resumes the current request, even when execution is inside a finally.
export class _await {
  constructor(value, method = "next") {
    this.value = value;
    this.method = method;
  }
}
