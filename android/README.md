# baihu for Android

The site in an app of its own: Java, no libraries, less than 100 KB. Android 11 or newer.

What it adds to the site:

- Music goes on when the app is left, with controls on the lock screen.
- A notification for new articles. `feed.xml` is read about every six hours.
- Links to baihu-tw.com open here, once the server answers `/.well-known/assetlinks.json`.
- Holding the icon offers 記事, 作品, 伝言板 and 管理, which asks to sign in.
- The bars of the phone take the colour of the site, and the screen runs at its highest rate.

Everything else is the site itself, so the app needs no update when the site changes.

## Build

    ./gradlew assembleDebug                                 # against baihu-tw.com
    ./gradlew assembleDebug -Psite=http://10.0.2.2:3000     # against a server on this computer
    ./gradlew assembleRelease                               # signed, if the key is there

The key is not in the repository. Put `baihu.jks` and `signing.properties` into this directory. An
app signed with another key cannot replace an installed one, and `assetlinks.json` names this key.
Raise `versionCode` and `versionName` in `app/build.gradle` for every release.
