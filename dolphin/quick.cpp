#include <KAbstractFileItemActionPlugin>
#include <KFileItemListProperties>
#include <KPluginFactory>
#include <QApplication>
#include <QDir>
#include <QEvent>
#include <QFileInfo>
#include <QMenu>

// KIO supplies the actual commands via the service menu. Only replace their
// static labels, so the actions also work without this optional plugin.
class QuickNames final : public KAbstractFileItemActionPlugin {
  Q_OBJECT
  QString base;
  QDir directory;

public:
  QuickNames(QObject *parent, const QVariantList &)
      : KAbstractFileItemActionPlugin(parent) {}
  QList<QAction *> actions(const KFileItemListProperties &selection,
                           QWidget *) override {
    const auto urls = selection.urlList();
    if (urls.isEmpty() || !selection.isLocal())
      return {};
    const QFileInfo first(urls.first().toLocalFile());
    directory = first.dir();
    base = urls.size() > 1 ? directory.dirName() : first.fileName();
    if (urls.size() == 1 && !first.isDir() && base.lastIndexOf('.') > 0)
      base.truncate(base.lastIndexOf('.'));
    if (base.isEmpty())
      base = "Archive";
    qApp->installEventFilter(this);
    return {};
  }
  bool eventFilter(QObject *obj, QEvent *event) override {
    if (event->type() != QEvent::Show)
      return false;
    auto *menu = qobject_cast<QMenu *>(obj);
    if (!menu)
      return false;
    // Update the child before it is sized. KDE may insert mnemonic markers.
    for (auto *item : menu->actions()) {
      if (item->menu() && item->text().remove('&') == "SevenZip FM") {
        menu = item->menu();
        break;
      }
    }
    if (menu->title().remove('&') != "SevenZip FM")
      return false;
    for (auto *action : menu->actions()) {
      for (const QString &ext : {QStringLiteral("7z"), QStringLiteral("zip")}) {
        const auto label = action->text().remove('&');
        const bool russian = label == QStringLiteral("Добавить в имя.") + ext;
        if (!russian && label != QStringLiteral("Add to name.") + ext)
          continue;
        auto name = base + "." + ext;
        for (int n = 2;
             n <= 1000 && (directory.exists(name) ||
                           QFileInfo(directory.filePath(name)).isSymLink());
             ++n)
          name = base + " (" + QString::number(n) + ")." + ext;
        action->setText((russian ? QStringLiteral("Добавить в ") : QStringLiteral("Add to ")) +
                        name.replace("&", "&&"));
      }
    }
    qApp->removeEventFilter(this);
    return false;
  }
};
K_PLUGIN_CLASS_WITH_JSON(QuickNames, "quick.json")
#include "quick.moc"
