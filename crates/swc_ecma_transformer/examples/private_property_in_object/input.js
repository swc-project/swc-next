export class Session {
  #token;
  static owns(value) {
    return #token in value;
  }
}
