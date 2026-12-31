# gomobile JNI 与 JS Bridge 反射入口不可混淆
-keep class com.muzixy.clashcore.** { *; }
-keep class com.muzixy.clash.ClashAndroidBridge { *; }
-keepclassmembers class com.muzixy.clash.ClashAndroidBridge {
    @android.webkit.JavascriptInterface <methods>;
}
