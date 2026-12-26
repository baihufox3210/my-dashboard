package com.baihu_tw.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.util.Log;
import android.util.Xml;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import org.xmlpull.v1.XmlPullParser;
import org.xmlpull.v1.XmlPullParserException;

/** Looks into the feed of the site a few times a day, and tells about articles that are new. */
public final class News extends JobService {
    private static final int JOB = 1;
    private static final long HOUR = 60 * 60 * 1000;

    record Article(String address, String title, String beginning) {}

    static void schedule(Context context) {
        JobScheduler jobs = context.getSystemService(JobScheduler.class);
        if (jobs.getPendingJob(JOB) != null) return;
        jobs.schedule(new JobInfo.Builder(JOB, new ComponentName(context, News.class))
                .setPeriodic(6 * HOUR)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setPersisted(true)
                .build());
    }

    @Override
    public boolean onStartJob(JobParameters job) {
        new Thread(() -> {
            try {
                tell(fetch());
            } catch (IOException | XmlPullParserException error) {
                Log.w("baihu", "no news this time", error);
            }
            jobFinished(job, false);
        }).start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters job) {
        return false;
    }

    private static List<Article> fetch() throws IOException, XmlPullParserException {
        HttpURLConnection connection = (HttpURLConnection) new URL(BuildConfig.SITE + "/feed.xml").openConnection();
        connection.setConnectTimeout(20_000);
        connection.setReadTimeout(20_000);
        try (InputStream feed = connection.getInputStream()) {
            return read(feed);
        } finally {
            connection.disconnect();
        }
    }

    static List<Article> read(InputStream feed) throws IOException, XmlPullParserException {
        List<Article> articles = new ArrayList<>();
        XmlPullParser xml = Xml.newPullParser();
        xml.setInput(feed, null);
        boolean inside = false;
        String address = "", title = "", beginning = "";
        for (int event = xml.next(); event != XmlPullParser.END_DOCUMENT; event = xml.next()) {
            String name = xml.getName();
            if (event == XmlPullParser.START_TAG && name.equals("item")) {
                inside = true;
                address = title = beginning = "";
            } else if (event == XmlPullParser.START_TAG && inside) {
                switch (name) {
                    case "link" -> address = xml.nextText();
                    case "title" -> title = xml.nextText();
                    case "description" -> beginning = xml.nextText();
                    default -> {}
                }
            } else if (event == XmlPullParser.END_TAG && name.equals("item")) {
                inside = false;
                articles.add(new Article(address, title, beginning));
            }
        }
        return articles;
    }

    /** The first look only remembers what is there. */
    private void tell(List<Article> articles) {
        SharedPreferences kept = getSharedPreferences("news", MODE_PRIVATE);
        Set<String> known = kept.getStringSet("known", null);
        Set<String> all = known == null ? new HashSet<>() : new HashSet<>(known);
        NotificationManager notes = getSystemService(NotificationManager.class);
        notes.createNotificationChannel(new NotificationChannel("news", getString(R.string.news), NotificationManager.IMPORTANCE_DEFAULT));
        for (Article article : articles) {
            if (!article.address().isEmpty() && all.add(article.address()) && known != null) {
                notes.notify(article.address(), 2, note(article));
            }
        }
        kept.edit().putStringSet("known", all).apply();
    }

    private Notification note(Article article) {
        Intent open = new Intent(Intent.ACTION_VIEW, Uri.parse(article.address()), this, MainActivity.class);
        return new Notification.Builder(this, "news")
                .setSmallIcon(R.drawable.moon)
                .setContentTitle(article.title())
                .setContentText(article.beginning())
                .setStyle(new Notification.BigTextStyle().bigText(article.beginning()))
                .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
                .setAutoCancel(true)
                .build();
    }
}
