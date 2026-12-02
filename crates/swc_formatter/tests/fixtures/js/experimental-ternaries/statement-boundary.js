flush();
isReadyToSend && hasConnection ? send() : retry();
