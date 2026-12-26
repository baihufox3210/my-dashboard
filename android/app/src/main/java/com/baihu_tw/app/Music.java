package com.baihu_tw.app;

import android.annotation.SuppressLint;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.webkit.WebView;

/** Keeps the music of the site playing when the app is left, with controls on the lock screen. */
public final class Music extends Service {
    private static final int NOTE = 1;
    private static final long PATIENCE = 10 * 60 * 1000;

    /** The page that plays. Only used on the main thread, and gone when the activity is. */
    @SuppressLint("StaticFieldLeak")
    static WebView site;
    static boolean playing;

    private static String title = "";
    private static long at;
    private static long length;
    /** Whether there is another song to go to. */
    private static boolean more;
    @SuppressLint("StaticFieldLeak")
    private static Music running;

    private final Handler later = new Handler(Looper.getMainLooper());
    private final Runnable giveUp = this::stopSelf;
    private MediaSession session;
    private final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            if (playing) press("toggle");
        }
    };

    static void report(Context context, boolean nowPlaying, String nowTitle, long nowAt, long nowLength, boolean nowMore) {
        playing = nowPlaying;
        title = nowTitle;
        at = nowAt;
        length = nowLength;
        more = nowMore;
        if (running != null) {
            running.show();
        } else if (playing) {
            try {
                context.startForegroundService(new Intent(context, Music.class));
            } catch (IllegalStateException ignored) {
                // Android does not allow it from the background. The music plays on without controls.
            }
        }
    }

    /** Uses the buttons of the site, so both always agree. */
    private static void press(String button) {
        if (site == null) return;
        site.onResume();
        site.evaluateJavascript("document.querySelector('.controls [data-do=" + button + "]')?.click()", null);
    }

    @Override
    public void onCreate() {
        super.onCreate();
        running = this;
        getSystemService(NotificationManager.class)
                .createNotificationChannel(new NotificationChannel("music", getString(R.string.music), NotificationManager.IMPORTANCE_LOW));
        session = new MediaSession(this, "baihu");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                if (!playing) press("toggle");
            }

            @Override
            public void onPause() {
                if (playing) press("toggle");
            }

            @Override
            public void onStop() {
                onPause();
            }

            @Override
            public void onSkipToNext() {
                press("next");
            }

            @Override
            public void onSkipToPrevious() {
                press("previous");
            }

            @Override
            public void onSeekTo(long position) {
                if (site != null) site.evaluateJavascript("window.baihuSeek?.(" + position + ")", null);
            }
        });
        session.setActive(true);
        registerReceiver(unplugged, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        show();
        String button = intent == null ? null : intent.getAction();
        if (button != null) press(button);
        return START_NOT_STICKY;
    }

    private void show() {
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, getString(R.string.app_name))
                .putLong(MediaMetadata.METADATA_KEY_DURATION, length)
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, BitmapFactory.decodeResource(getResources(), R.mipmap.icon_picture))
                .build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_SEEK_TO
                        | (more ? PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS : 0))
                .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, at, playing ? 1 : 0)
                .build());
        Notification.MediaStyle style = new Notification.MediaStyle().setMediaSession(session.getSessionToken());
        Notification.Builder note = new Notification.Builder(this, "music")
                .setSmallIcon(R.drawable.note)
                .setContentTitle(title)
                .setContentText(getString(R.string.app_name))
                .setContentIntent(PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE))
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setShowWhen(false);
        if (more) note.addAction(action("previous", R.drawable.previous, R.string.previous));
        note.addAction(action("toggle", playing ? R.drawable.pause : R.drawable.play, playing ? R.string.pause : R.string.play));
        if (more) note.addAction(action("next", R.drawable.next, R.string.next));
        note.setStyle(more ? style.setShowActionsInCompactView(0, 1, 2) : style.setShowActionsInCompactView(0));
        startForeground(NOTE, note.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        later.removeCallbacks(giveUp);
        if (!playing) later.postDelayed(giveUp, PATIENCE);
    }

    private Notification.Action action(String button, int icon, int label) {
        Intent press = new Intent(this, Music.class).setAction(button);
        PendingIntent intent = PendingIntent.getService(this, 0, press, PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(Icon.createWithResource(this, icon), getString(label), intent).build();
    }

    @Override
    public void onDestroy() {
        running = null;
        playing = false;
        later.removeCallbacks(giveUp);
        unregisterReceiver(unplugged);
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
