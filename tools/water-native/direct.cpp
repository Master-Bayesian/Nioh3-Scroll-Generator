// Independent dense reference for the categorical ridge experiment.
// C++17, serial upper-triangular Cholesky. No shared solver or training code.
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <numeric>
#include <sstream>
#include <stdexcept>
#include <vector>
using Vec=std::vector<double>;
using Sample=std::array<int,13>;
struct Record { int phase; Sample x; int total; };
double k(const Sample& a,const Sample& b,int method) {
    int equal=0;
    for(int j=0;j<13;++j)equal+=a[j]==b[j];
    if(method==0)return (1.+equal)/14.;
    if(method==1)return (24.+24.*equal+equal*(equal-1))/492.;
    double decay=1.;
    for(int i=equal;i<13;++i)decay*=.75;
    return decay;
}
void fit(const std::vector<Record>& rows,int method,int fold,std::ostream& predictions,std::ostream& info) {
    const char* names[]={"Additive","Pair","Gaussian"};
    std::vector<const Record*> learned,unseen;
    for(const auto &r:rows) {
        if(r.phase<fold)learned.push_back(&r);
        if(r.phase==fold)unseen.push_back(&r);
    }
    const int n=static_cast<int>(learned.size());
    if(n<2||n>5000||unseen.empty())throw std::runtime_error("size");
    auto start=std::chrono::steady_clock::now();
    double bias=0;
    for(auto r:learned)bias+=r->total;
    bias/=n;
    Vec R(std::size_t(n)*n),b(n);
    const auto row=[&](int i){return R.data()+std::size_t(i)*n;};
    for(int i=0;i<n;++i){
        b[i]=learned[i]->total-bias;
        row(i)[i]=1.01;
        for(int j=i+1;j<n;++j)row(i)[j]=k(learned[i]->x,learned[j]->x,method);
    }
    // A = R^T R. Update trailing rows in contiguous order.
    for(int l=0;l<n;++l) {
        auto u=row(l);
        if(!(u[l]>0.0))throw std::runtime_error("pivot");
        u[l]=std::sqrt(u[l]);
        for(int j=l+1;j<n;++j)u[j]/=u[l];
        for(int i=l+1;i<n;++i){
            auto v=row(i);
            double scale=u[i];
            for(int j=i;j<n;++j)v[j]-=scale*u[j];
        }
    }
    Vec a=b;
    for(int i=0;i<n;++i){
        for(int j=0;j<i;++j)a[i]-=row(j)[i]*a[j];
        a[i]/=row(i)[i];
    }
    for(int i=n-1;i>=0;--i){
        for(int j=i+1;j<n;++j)a[i]-=row(i)[j]*a[j];
        a[i]/=row(i)[i];
    }
    const auto estimate=[&](const Sample& x){
        double value=0;
        for(int i=0;i<n;++i)value+=a[i]*k(x,learned[i]->x,method);
        return value;
    };
    double ss=0,bb=0;
    for(int i=0;i<n;++i){
        double error=estimate(learned[i]->x)+.01*a[i]-b[i];
        ss+=error*error;bb+=b[i]*b[i];
    }
    double relative=std::sqrt(ss/std::max(1.,bb));
    if(!(relative<1.e-8))throw std::runtime_error("residual");
    for(size_t i=0;i<unseen.size();++i)
        predictions<<fold<<","<<names[method]<<","<<i<<","<<bias+estimate(unseen[i]->x)<<"\n";
    auto ms=std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now()-start).count();
    info<<fold<<","<<names[method]<<","<<n<<","<<unseen.size()<<","<<relative<<","<<ms<<"\n"<<std::flush;
    std::cout<<fold<<" "<<names[method]<<" residual "<<relative<<" ms "<<ms<<std::endl;
}
int main(int argc,char**argv)try{
    if(argc!=4)throw std::runtime_error("pass owned.csv predictions.csv fit.csv");
    std::ifstream file(argv[1]);
    std::ofstream pred(argv[2]),info(argv[3]);
    if(!file||!pred||!info)throw std::runtime_error("file");
    pred<<"fold,method,test_row,prediction\n"<<std::setprecision(17);
    info<<"fold,method,training,testing,residual,ms\n"<<std::setprecision(14);
    std::string line;
    std::vector<Record> rows;
    while(std::getline(file,line)){
        std::replace(line.begin(),line.end(),',',' ');
        std::istringstream s(line);
        Record r{};
        s>>r.phase;
        for(int& id:r.x)s>>id;
        if(!(s>>r.total)||r.phase<0||r.phase>4)throw std::runtime_error("case");
        rows.push_back(r);
    }
    for(int i=1;i<=4;++i)for(int m=0;m<3;++m)fit(rows,m,i,pred,info);
    return 0;
}catch(const std::exception& e){std::cerr<<e.what()<<"\n";return 1;}
