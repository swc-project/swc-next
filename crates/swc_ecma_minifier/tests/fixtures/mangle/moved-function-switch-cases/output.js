function register(dep){function handler(x){dep(x)}listen(function(){var dep=get();switch(flag){case"ready":handler(dep);break;case"busy":observe()}})}
