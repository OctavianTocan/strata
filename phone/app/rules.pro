# iroh calls its Rust library through JNA, which finds classes and fields by name.
-keep class computer.iroh.** { *; }
-keep class com.sun.jna.** { *; }
-dontwarn java.awt.**
