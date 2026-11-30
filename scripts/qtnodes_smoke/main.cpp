#include <QtNodes/DataFlowGraphModel>
#include <QtNodes/DataFlowGraphicsScene>
#include <QtNodes/GraphicsView>
#include <QtNodes/NodeDelegateModelRegistry>

#include <QApplication>
#include <QFile>
#include <memory>

int main(int argc, char **argv)
{
    QApplication app(argc, argv);
    Q_INIT_RESOURCE(resources);
    auto registry = std::make_shared<QtNodes::NodeDelegateModelRegistry>();
    QtNodes::DataFlowGraphModel model(registry);
    QtNodes::DataFlowGraphicsScene scene(model);
    QtNodes::GraphicsView view(&scene);
    return QFile::exists(":/DefaultStyle.json") && model.allNodeIds().empty() ? 0 : 1;
}
