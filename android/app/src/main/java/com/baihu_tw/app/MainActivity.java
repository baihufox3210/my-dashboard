package com.baihu_tw.app;

import android.Manifest;
import android.app.Activity;
import android.app.DownloadManager;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.SystemClock;
import android.view.Display;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.webkit.CookieManager;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.IOException;
import java.util.Scanner;

/** The site, with what a browser does around it: links, uploads, downloads and the bars. */
public final class MainActivity extends Activity {
    private static final int CHOOSE_FILE = 1;
    private static final Uri SITE = Uri.parse(BuildConfig.SITE);

    private FrameLayout frame;
    private WebView web;
    private LinearLayout offline;
    private TextView offlineText;
    private Button again;
    private String script;
    /** When the program that draws the pages last stopped. */
    private static long stopped = -Long.MAX_VALUE / 2;
    private boolean failed;
    private boolean broken;
    private ValueCallback<Uri[]> chosen;
    private final ConnectivityManager.NetworkCallback back = new ConnectivityManager.NetworkCallback() {
        @Override
        public void onAvailable(Network network) {
            runOnUiThread(() -> {
                if (offline.getVisibility() == View.VISIBLE && !broken) web.reload();
            });
        }
    };

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        try (Scanner file = new Scanner(getAssets().open("site.js"), "UTF-8")) {
            script = file.useDelimiter("\\A").next();
        } catch (IOException error) {
            throw new IllegalStateException(error);
        }
        frame = new FrameLayout(this);
        web = new WebView(this);
        frame.addView(web);
        frame.addView(offline = offlineNote());
        setContentView(frame);
        getWindow().setDecorFitsSystemWindows(false);
        frame.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return WindowInsets.CONSUMED;
        });
        paint(Color.BLACK);
        smooth();
        prepare();
        getSystemService(ConnectivityManager.class).registerDefaultNetworkCallback(back);
        Music.site = web;

        if (state == null || web.restoreState(state) == null) web.loadUrl(address(getIntent()));
        News.schedule(this);
        askForNotifications(state == null);
    }

    private void prepare() {
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        // Playing from the lock screen is not a touch on the page.
        settings.setMediaPlaybackRequiresUserGesture(false);
        web.setBackgroundColor(Color.BLACK);
        web.setOverScrollMode(View.OVER_SCROLL_NEVER);
        web.addJavascriptInterface(new Reports(), "BaihuApp");
        web.setWebViewClient(new Pages());
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> result, FileChooserParams wish) {
                if (chosen != null) chosen.onReceiveValue(null);
                chosen = result;
                try {
                    startActivityForResult(wish.createIntent(), CHOOSE_FILE);
                } catch (ActivityNotFoundException error) {
                    chosen = null;
                    return false;
                }
                return true;
            }
        });
        web.setDownloadListener((url, agent, disposition, type, length) -> {
            if (!URLUtil.isHttpsUrl(url)) return;
            String name = URLUtil.guessFileName(url, disposition, type);
            DownloadManager.Request request = new DownloadManager.Request(Uri.parse(url))
                    .setMimeType(type)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                    .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
            String cookies = own(Uri.parse(url)) ? CookieManager.getInstance().getCookie(url) : null;
            if (cookies != null) request.addRequestHeader("Cookie", cookies);
            getSystemService(DownloadManager.class).enqueue(request);
        });
    }

    /** The highest rate the screen has at its current size. */
    private void smooth() {
        Display display = getDisplay();
        if (display == null) return;
        Display.Mode best = display.getMode();
        for (Display.Mode mode : display.getSupportedModes()) {
            boolean same = mode.getPhysicalWidth() == best.getPhysicalWidth() && mode.getPhysicalHeight() == best.getPhysicalHeight();
            if (same && mode.getRefreshRate() > best.getRefreshRate()) best = mode;
        }
        WindowManager.LayoutParams window = getWindow().getAttributes();
        window.preferredDisplayModeId = best.getModeId();
        getWindow().setAttributes(window);
    }

    private LinearLayout offlineNote() {
        LinearLayout note = new LinearLayout(this);
        note.setOrientation(LinearLayout.VERTICAL);
        note.setGravity(Gravity.CENTER);
        note.setVisibility(View.GONE);
        note.setClickable(true);
        offlineText = new TextView(this);
        offlineText.setText(R.string.offline);
        offlineText.setTextSize(17);
        offlineText.setLetterSpacing(.08f);
        offlineText.setGravity(Gravity.CENTER);
        again = new Button(this, null, android.R.attr.borderlessButtonStyle);
        again.setText(R.string.again);
        again.setOnClickListener(button -> tryAgain());
        note.addView(offlineText);
        note.addView(again, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        return note;
    }

    /** A web view whose program stopped cannot be used any more. */
    private void tryAgain() {
        if (broken) recreate();
        else web.reload();
    }

    /** Gives the bars of the phone the colour of the bar at the top of the site. */
    private void paint(int colour) {
        frame.setBackgroundColor(colour);
        offline.setBackgroundColor(colour);
        boolean light = Color.luminance(colour) > .4;
        int ink = light ? Color.BLACK : Color.WHITE;
        offlineText.setTextColor(ink);
        again.setTextColor(ink);
        int dark = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars != null) bars.setSystemBarsAppearance(light ? dark : 0, dark);
    }

    /** Asked for the second time the app is opened, when it is clear that somebody wants to keep it. */
    private void askForNotifications(boolean opened) {
        SharedPreferences kept = getSharedPreferences("app", MODE_PRIVATE);
        int times = kept.getInt("opened", 0) + (opened ? 1 : 0);
        kept.edit().putInt("opened", times).apply();
        if (Build.VERSION.SDK_INT >= 33 && opened && times == 2
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 0);
        }
    }

    private static boolean own(Uri address) {
        return SITE.getScheme().equals(address.getScheme()) && SITE.getAuthority().equals(address.getAuthority());
    }

    /** Signing in to the guestbook has to happen where the cookies of the site are. */
    private static boolean signIn(Uri address) {
        String path = address.getPath();
        return "https".equals(address.getScheme()) && "github.com".equals(address.getAuthority()) && path != null
                && (path.equals("/login") || path.startsWith("/login/") || path.equals("/session") || path.startsWith("/sessions/"));
    }

    private static String address(Intent intent) {
        Uri wanted = intent.getData();
        return wanted != null && own(wanted) ? wanted.toString() : BuildConfig.SITE + "/";
    }

    private final class Pages extends WebViewClient {
        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri address = request.getUrl();
            if (!request.isForMainFrame() || own(address) || signIn(address)) return false;
            String scheme = address.getScheme();
            if ("https".equals(scheme) || "http".equals(scheme) || "mailto".equals(scheme)) {
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, address).addCategory(Intent.CATEGORY_BROWSABLE));
                } catch (ActivityNotFoundException ignored) {
                    // Nothing on this phone opens it.
                }
            }
            return true;
        }

        @Override
        public void onPageStarted(WebView view, String url, Bitmap icon) {
            failed = false;
            listen(url);
        }

        @Override
        public void onPageCommitVisible(WebView view, String url) {
            listen(url);
        }

        @Override
        public void onPageFinished(WebView view, String url) {
            listen(url);
            offline.setVisibility(failed ? View.VISIBLE : View.GONE);
        }

        @Override
        public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
            if (!request.isForMainFrame()) return;
            failed = true;
            offline.setVisibility(View.VISIBLE);
        }

        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            stopService(new Intent(MainActivity.this, Music.class));
            boolean again = SystemClock.elapsedRealtime() - stopped < 60_000;
            stopped = SystemClock.elapsedRealtime();
            if (again) {
                broken = true;
                Music.site = null;
                offline.setVisibility(View.VISIBLE);
            } else {
                recreate();
            }
            return true;
        }

        private void listen(String url) {
            if (own(Uri.parse(url))) web.evaluateJavascript(script, null);
        }
    }

    /** What `site.js` reports. Other pages could call this too, so they are not listened to. */
    private final class Reports {
        @JavascriptInterface
        public void colour(String colour) {
            onSite(() -> {
                try {
                    paint(Color.parseColor(colour.length() == 4 ? colour.replaceAll("([0-9a-fA-F])", "$1$1") : colour));
                } catch (IllegalArgumentException ignored) {
                    // Not one that Android can read, so the bars stay as they are.
                }
            });
        }

        @JavascriptInterface
        public void song(boolean playing, String title, double at, double length, boolean more) {
            onSite(() -> Music.report(MainActivity.this, playing, title, (long) at, (long) length, more));
        }

        private void onSite(Runnable work) {
            runOnUiThread(() -> {
                String url = isDestroyed() ? null : web.getUrl();
                if (url != null && own(Uri.parse(url))) work.run();
            });
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != CHOOSE_FILE || chosen == null) return;
        Uri[] files = WebChromeClient.FileChooserParams.parseResult(result, data);
        if (result == RESULT_OK && data != null && data.getClipData() != null) {
            files = new Uri[data.getClipData().getItemCount()];
            for (int i = 0; i < files.length; i++) files[i] = data.getClipData().getItemAt(i).getUri();
        }
        chosen.onReceiveValue(files);
        chosen = null;
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        if (broken) recreate();
        else if (intent.getData() != null) web.loadUrl(address(intent));
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (!broken && web.canGoBack()) web.goBack();
        else moveTaskToBack(true);
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        if (!broken) web.saveState(state);
    }

    @Override
    protected void onStart() {
        super.onStart();
        if (!broken) web.onResume();
    }

    @Override
    protected void onStop() {
        super.onStop();
        CookieManager.getInstance().flush();
        if (!broken && !Music.playing) web.onPause();
    }

    @Override
    protected void onDestroy() {
        getSystemService(ConnectivityManager.class).unregisterNetworkCallback(back);
        if (Music.site == web) {
            Music.site = null;
            stopService(new Intent(this, Music.class));
        }
        frame.removeAllViews();
        web.destroy();
        super.onDestroy();
    }
}
