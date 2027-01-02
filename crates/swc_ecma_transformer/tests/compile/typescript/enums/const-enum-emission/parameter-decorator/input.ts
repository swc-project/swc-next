const enum Token {
  Service = 1,
}
class Controller {
  constructor(@inject(Token.Service) service: Service) {}
}
